//! Writer PDF preview. Legacy opaque radial gradients are a stack of
//! progressively smaller cubic paths on the document twip grid.
use super::{channels, GradientKind, Placement, PageGrid, Point};
use image::RgbaImage;
use std::f64::consts::PI;

type Span = [i32;2];
const EMPTY:Span=[i32::MAX,i32::MIN];

fn midpoint(a:Point,b:Point)->Point{[(a[0]+b[0])/2.,(a[1]+b[1])/2.]}

// Convex paths have a single interval per subscanline. Accumulate both
// endpoints of each edge segment within the 4x4 coverage grid.
fn curve(rows:&mut [Span],offset:i32,[a,b,c,d]:[Point;4],depth:u8){
    let m=midpoint(a,d);
    let flat=|p:Point|(p[0]-m[0]).powi(2)+(p[1]-m[1]).powi(2)<=1.;
    if depth<16 && !(flat(b)&&flat(c)){
        let (ab,bc,cd)=(midpoint(a,b),midpoint(b,c),midpoint(c,d));
        let (l,r)=(midpoint(ab,bc),midpoint(bc,cd));
        let t=midpoint(l,r);
        curve(rows,offset,[a,ab,l,t],depth+1);
        curve(rows,offset,[t,r,cd,d],depth+1);
        return;
    }
    let ([x,y],[u,v])=if a[1]>d[1]{(d,a)}else{(a,d)};
    let slope=if y==v{0.}else{(u-x)/(v-y)};
    let base=4.*x-4.*y*slope;
    let start=((y*4.).floor() as i32).max(offset);
    let end=((v*4.).floor() as i32).min(offset+rows.len() as i32-1);
    for i in start..=end{
        let t=f64::from(i);
        let lo=if t<=4.*y{x*4.}else{base+t*slope};
        let hi=if t+1.>4.*v{u*4.}else{(base+(t+1.)*slope).clamp(x.min(u)*4.,x.max(u)*4.)};
        let span=&mut rows[(i-offset) as usize];
        span[0]=span[0].min(lo.min(hi).floor() as i32);
        span[1]=span[1].max(hi.max(lo).floor() as i32+1);
    }
}

// PDF point coordinates are decimal numbers with two fractional digits.
// Keep their evaluation order at exact subpixel boundaries.
fn points(twips:f64)->f64{
    let n=twips.round() as i64;
    let frac=(n%20)*5;
    (n/20) as f64+(frac/10) as f64*0.1+(frac%10) as f64*(0.1*0.1)
}

fn circle()->[[Point;4];12]{
    let (s,c)=(PI/6.).sin_cos();
    let k=4./3.*(PI/24.).tan();
    let mut a=[1.,0.];
    std::array::from_fn(|i|{
        let [x,y]=a;
        let mut b=[x*c-y*s,x*s+y*c];
        // Join independently constructed quadrants at their shared axis.
        if i%3==2 {b=midpoint(b,[[0.,1.],[-1.,0.],[0.,-1.],[1.,0.]][i/3]);}
        let [u,v]=b;
        let arc=[a,[x-y*k,y+x*k],[u+v*k,v-u*k],b];
        a=b;
        arc
    })
}

pub(super) fn draw(p:&Placement,grid:PageGrid,out:&mut RgbaImage)->bool{
    if !matches!(p.paint.brush.kind,GradientKind::Radial){return false}
    let (inner,outer,border)=match p.paint.brush.stops.as_slice(){
        [a,b]=>(a,b,0.),
        [a,b,c] if channels(a.color)==channels(b.color)=>(a,c,(f64::from(b.position)*100000.).round()/100000.),
        _=>return false
    };
    let (from,to)=(channels(outer.color),channels(inner.color));
    if from[3]!=255||to[3]!=255||inner.position!=0.||outer.position!=1.{return false}
    let steps=(0..3).map(|i|from[i].abs_diff(to[i])).max().unwrap().div_ceil(2);
    let [l,t,r,b]=p.bounds;
    let scale=f64::from(grid.dpi)/1440.;
    let center=[l+(r-l)*p.paint.center[0],t+(b-t)*p.paint.center[1]];
    let radius=(r-l).hypot(b-t)*0.5*(1.-border);
    let corners=p.corners.map(|pt|pt.map(|v|v*scale));
    let rect=!p.paint.geometry.ellipse && corners[0][0]==corners[3][0] && corners[0][1]==corners[1][1];
    let [left,top,right,bottom]=p.bounds.map(|v|v*scale);
    let y0=top.max(0.) as u32;
    let y1=(bottom.ceil() as u32).min(grid.height);
    let x0=left.max(0.) as u32;
    let x1=(right.ceil() as u32).min(grid.width);
    if y1<=y0 || x1<=x0{return true}
    let mut rows=vec![EMPTY;4*(y1-y0) as usize];
    let arcs=circle();
    let height=(grid.page_height/scale).round();
    let mut bands=Vec::new();
    for i in 1..steps{
        rows.fill(EMPTY);
        let rad=radius*f64::from(steps-i)/f64::from(steps);
        for arc in arcs{
            curve(&mut rows,y0 as i32*4,arc.map(|[x,y]|[
                points(center[0]+x*rad)*(scale*20.),
                grid.page_height-points(height-(center[1]+y*rad))*(scale*20.)
            ]),0);
        }
        let t=f64::from(i)/f64::from(steps-1);
        let rgb:[u8;3]=std::array::from_fn(|k|(f64::from(from[k])*(1.-t)+f64::from(to[k])*t).round() as u8);
        bands.push((rgb,rows.clone()));
    }
    for y in y0..y1{
        let start=4*(y-y0) as usize;
        for x in x0..x1{
            let (u,v)=(f64::from(x)+0.5,f64::from(y)+0.5);
            if !rect && !p.contains(corners,u,v){continue}
            let mut alpha=if !rect || (u>=left && u<right && v>=top && v<bottom){255u32}else{0};
            let mut dst=from.map(u32::from);
            let mut lo=x as i32*4;
            let mut hi=lo+4;
            if rect {lo=lo.max((4.*left).floor() as i32);hi=hi.min((4.*right).floor() as i32);}
            for (rgb,spans) in &bands{
                let n:i32=spans[start..start+4].iter().map(|&[l,r]|(hi.min(r).saturating_sub(lo.max(l))).max(0)).sum();
                if n==0{break}
                let a=(255.*(f64::from(n)/16.).powf(1.5)).round() as u32;
                alpha+=a-(alpha*a+127)/255;
                for k in 0..3{dst[k]=((alpha-a)*dst[k]+a*u32::from(rgb[k]))/alpha;}
            }
            let pixel=&mut out[(x,y)];
            for k in 0..3{pixel[k]=((dst[k]*alpha+u32::from(pixel[k])*(255-alpha)+127)/255) as u8;}
        }
    }
    true
}
