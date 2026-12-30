//! Normalized legacy Writer fills. The portable SVG is produced by our ODF
//! adapter, never inferred from user pictures. The document model retains
//! centered radial and linear (including expanded axial) paints directly.
#[path="odt-gradient-print.rs"]
mod print;
use super::PageGrid;
use base64::{Engine,engine::general_purpose::STANDARD};
use casual_doc_layout::display::{Color,DisplayList,Fill,Gradient,GradientKind,GradientStop,PaintItem,ShapeGeometry};
use casual_doc_render::MediaSource;
use image::RgbaImage;
use std::{collections::BTreeMap,sync::Arc};

type Point=[f64;2];
const EMU:f64=635.;

#[derive(Clone)]
struct Geometry {
    // Object-local EMU, then affine map into the anchored viewport.
    size:Point,
    matrix:[f64;6],
    ellipse:bool,
}

struct Paint {
    geometry: Geometry,
    center:Point,
    brush:Gradient,
    outline:Option<Vec<u8>>,
}

#[derive(Default,Clone)]
pub(crate) struct Catalog(BTreeMap<String,Arc<Paint>>);
impl Catalog {
    pub(crate) fn insert(&mut self,key:&str,data:&[u8]){
        if let Some(paint)=decode(data) {self.0.insert(key.to_owned(),Arc::new(paint));}
    }
}

fn numbers<const N:usize>(s:&str)->Option<[f64;N]> {
    let mut fields=s.split_whitespace();
    let result=std::array::from_fn(|_|fields.next().and_then(|n|n.parse::<f64>().ok()).unwrap_or(f64::NAN));
    (fields.next().is_none()&&result.iter().all(|v|v.is_finite())).then_some(result)
}

// Only normalized paint resources generated during import enter this decoder.
// The portable SVG remains usable when the destination has no Writer painter.
fn decode(bytes:&[u8])->Option<Paint>{
    if !bytes.starts_with(b"<svg ") {return None}
    let doc=roxmltree::Document::parse(std::str::from_utf8(bytes).ok()?).ok()?;
    let root=doc.root_element();
    if root.attribute("data-odf-paint")?!="radial" {return None}
    let size=numbers(root.attribute("data-bounds")?)?;
    let center=numbers(root.attribute("data-center")?)?;
    let matrix=numbers(root.attribute("data-matrix")?)?;
    let mut ellipse=false;
    let mut outline=None;
    let mut stops=Vec::new();
    for n in root.descendants().filter(|n|n.is_element()){
        match n.tag_name().name(){
            "ellipse"=>ellipse=true,
            "stop"=>{
                let rgb=u32::from_str_radix(n.attribute("stop-color")?.strip_prefix('#')?,16).ok()?;
                let [_,r,g,b]=rgb.to_be_bytes();
                let a=(n.attribute("stop-opacity")?.parse::<f64>().ok()?*255.).round() as u8;
                let position=n.attribute("offset")?.parse::<f32>().ok()?;
                stops.push(GradientStop{position,color:Color{r,g,b,a}});
            }
            "image"=>outline=Some(STANDARD.decode(n.attribute(("http://www.w3.org/1999/xlink","href"))?.strip_prefix("data:image/png;base64,")?).ok()?),
            _=>{}
        }
    }
    (stops.len()>=2).then_some(Paint{geometry:Geometry{size,matrix,ellipse},center,brush:Gradient{kind:GradientKind::Radial,stops},outline})
}

struct Placement{
    paint:Arc<Paint>,
    corners:[Point;4],
    bounds:[f64;4],
}

impl Geometry{
    fn place(&self,origin:Point)->[Point;4]{
        let [a,b,mut c,d,x,y]=self.matrix;
        let [w,h]=self.size.map(|n|(n/EMU).round()-1.);
        let [left,top]=[(origin[0]+x/EMU).round(),(origin[1]+y/EMU).round()];
        // Writer stores shear angles in hundredths of a degree.
        if a==1. && b==0. && d==1. {c=((c.atan().to_degrees()*100.).round()/100.).to_radians().tan()}
        [[0.,0.],[w,0.],[w,h],[0.,h]].map(|[u,v]|[left+a*u+c*v,top+b*u+d*v])
    }
}

#[derive(Default)]
pub(super) struct Fills(BTreeMap<usize,Placement>,bool);
impl Fills {
    pub(super) fn classify(scene:&DisplayList,catalog:&Catalog,grid:PageGrid,preview:bool)->Self{
        let mut fills=Self(BTreeMap::new(),preview);
        let mut budget=16_000_000.;
        for (index,item) in scene.items.iter().enumerate(){
            let (paint,rect)=match item {
                PaintItem::Image{media,rect,crop:None,transform:None,opacity:None}=>{
                    let Some(p)=catalog.0.get(media) else {continue};(p.clone(),rect)
                }
                PaintItem::Shape{geometry,fill:Some(Fill::Gradient(brush)),stroke:None,transform:None,..} if !brush.stops.is_empty()=>{
                    let (rect,ellipse)=match geometry {ShapeGeometry::Rect{rect}=>(rect,false),ShapeGeometry::Ellipse{rect}=>(rect,true),_=>continue};
                    let size=[rect.size.width.0,rect.size.height.0].map(|n|f64::from(n)*EMU);
                    (Arc::new(Paint{geometry:Geometry{size,matrix:[1.,0.,0.,1.,0.,0.],ellipse},center:[0.5;2],brush:brush.clone(),outline:None}),rect)
                }
                _=>continue
            };
            let corners=paint.geometry.place([rect.origin.x.0,rect.origin.y.0].map(f64::from));
            let [l,t]=[0,1].map(|i|corners.iter().map(|p|p[i]).fold(f64::INFINITY,f64::min));
            let [r,b]=[0,1].map(|i|corners.iter().map(|p|p[i]).fold(f64::NEG_INFINITY,f64::max));
            let area=(r-l)*(b-t)*(f64::from(grid.dpi)/1440.).powi(2);
            if !(1.0..=budget).contains(&area) || (r-l).max(b-t)>1_000_000. {continue}
            budget-=area;
            fills.0.insert(index,Placement{paint,corners,bounds:[l,t,r,b]});
        }
        fills
    }
    pub(super) fn has(&self,index:usize)->bool{self.0.contains_key(&index)}
    pub(super) fn is_empty(&self)->bool{self.0.is_empty()}
    pub(super) fn paint(&self,index:usize,grid:PageGrid,out:&mut RgbaImage)->Option<Option<Outline<'_>>>{
        let placement=self.0.get(&index)?;
        if !self.1 || !print::draw(placement,grid,out) {placement.draw(grid,out);}
        Some(placement.paint.outline.as_deref().map(Outline))
    }
}
pub(super) struct Outline<'a>(&'a [u8]);
impl MediaSource for Outline<'_>{
    fn media_bytes(&self,_:&str)->Option<&[u8]>{Some(self.0)}
}

fn channels(c:Color)->[u8;4]{[c.r,c.g,c.b,c.a]}

// Legacy offsets are ordered from the centre outwards. Equal positions
// select the last stop at the discontinuity. Extend by padding both ends.
fn color(stops:&[GradientStop],distance:f64)->[u8;4]{
    let i=stops.partition_point(|s|f64::from(s.position)<=distance);
    if i==0{return channels(stops[0].color)}
    if i==stops.len(){return channels(stops[i-1].color)}
    let (a,b)=(stops[i-1],stops[i]);
    let pos=|n:f32|(f64::from(n)*100000.).round()/100000.;
    let v=(distance-pos(a.position))/(pos(b.position)-pos(a.position));
    let [lo,hi]=[a,b].map(|s|channels(s.color));
    std::array::from_fn(|j|(f64::from(lo[j])*(1.-v)+f64::from(hi[j])*v).round() as u8)
}

impl Placement{
    fn draw(&self,grid:PageGrid,out:&mut RgbaImage){
        let scale=f64::from(grid.dpi.round())/1440.;
        let [l,t,r,b]=self.bounds.map(|v|(v*scale).round());
        let [w,h]=[r-l+2.,b-t+2.];
        let [cx,cy]=[(w*self.paint.center[0]).floor()-1.,(h*self.paint.center[1]).floor()-1.];
        let stops=&self.paint.brush.stops;
        let border=if stops.len()>=3 && channels(stops[0].color)==channels(stops[1].color){f64::from(stops[1].position)}else{0.};
        let diameter=w.hypot(h).round();
        let radius=(diameter-(diameter*border).floor())/2.;
        let corners=self.corners.map(|p|p.map(|v|(v*scale).round()));
        let linear=match self.paint.brush.kind{
            GradientKind::Linear{angle_deg}=>Some(f64::from(angle_deg).to_radians().sin_cos()),
            GradientKind::Radial=>None,
        };
        for j in t.max(0.) as u32..((b+1.).max(0.) as u32).min(grid.height){
            for i in l.max(0.) as u32..((r+1.).max(0.) as u32).min(grid.width){
                let (x,y)=(f64::from(i),f64::from(j));
                if !self.contains(corners,x,y){continue}
                let distance=if let Some((sin,cos))=linear{
                    0.5+((x-l-w/2.)*cos+(y-t-h/2.)*sin)/(w*cos.abs()+h*sin.abs())
                }else{
                    let dx=(x-l+0.005) as f32-cx as f32;
                    let dy=(y-t+0.005) as f32-cy as f32;
                    f64::from(f64::from(dx).hypot(f64::from(dy)) as f32)/radius
                };
                let rgba=color(stops,distance);
                let alpha=u32::from(rgba[3]);
                let pixel=&mut out[(i,j)];
                for k in 0..3{pixel[k]=((u32::from(rgba[k])*alpha+u32::from(pixel[k])*(255-alpha)+127)/255) as u8;}
            }
        }
    }

    fn contains(&self,[p,u,_,v]:[Point;4],x:f64,y:f64)->bool{
        let (a,b,c,d)=(u[0]-p[0],u[1]-p[1],v[0]-p[0],v[1]-p[1]);
        let det=a*d-b*c;
        let (x,y)=(x-p[0],y-p[1]);
        let (s,t)=((d*x-c*y)/det,(a*y-b*x)/det);
        if self.paint.geometry.ellipse {(2.*s-1.).hypot(2.*t-1.)<=1.}
        else {(0.0..=1.).contains(&s)&&(0.0..=1.).contains(&t)}
    }
}
