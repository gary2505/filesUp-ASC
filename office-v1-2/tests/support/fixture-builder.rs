#![allow(dead_code)] // One fixture corpus is shared by independent integration suites.
use std::io::{Cursor, Read, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn package(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(if *name == "mimetype" {
                    CompressionMethod::Stored
                } else {
                    CompressionMethod::Deflated
                }),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub fn part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut output)
        .unwrap();
    output
}

pub fn with_part(bytes: &[u8], name: &str, replacement: &[u8]) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entries = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let path = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if path == name {
            data = replacement.to_vec();
        }
        entries.push((path, data));
    }
    package(
        &entries
            .iter()
            .map(|(path, data)| (path.as_str(), data.as_slice()))
            .collect::<Vec<_>>(),
    )
}

pub fn docx(unknown: bool) -> Vec<u8> {
    let extra = if unknown {
        "<x:keep x:value=\"untouched\">opaque</x:keep>"
    } else {
        ""
    };
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:x="urn:filesup:regression"><w:body><w:p><w:r><w:t xml:space="preserve">Hello café 👩‍💻</w:t></w:r></w:p><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Keep me</w:t></w:r>{extra}</w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    package(&[
        ("[Content_Types].xml", br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
        ("word/document.xml", document.as_bytes()),
        ("custom/opaque.bin", b"filesup-preservation-sentinel"),
    ])
}

pub fn odt(unknown: bool) -> Vec<u8> {
    let extra = if unknown {
        "<x:keep x:value=\"untouched\">opaque</x:keep>"
    } else {
        ""
    };
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:x="urn:filesup:regression" office:version="1.3"><office:body><office:text><text:p>Hello café 👩‍💻</text:p><text:p>Keep me{extra}</text:p></office:text></office:body></office:document-content>"#
    );
    package(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("META-INF/manifest.xml", br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="custom/opaque.bin" manifest:media-type="application/octet-stream"/></manifest:manifest>"#),
        ("content.xml", document.as_bytes()),
        ("custom/opaque.bin", b"filesup-preservation-sentinel"),
    ])
}

pub const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4, 0,
    0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5, 1, 1,
    39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const DOCX_IMAGE: &str = r#"<w:p><w:r><w:drawing xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><wp:inline><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Preserved image"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="test.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImage"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
const ODT_IMAGE: &str = r#"<text:p><draw:frame xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" draw:name="Preserved image" text:anchor-type="as-char" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/test.png" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame></text:p>"#;

pub fn complex(format: &str) -> Vec<u8> {
    let base = if format == "docx" {
        docx(true)
    } else {
        odt(true)
    };
    let mut archive = ZipArchive::new(Cursor::new(base)).unwrap();
    let mut parts: Vec<(String, Vec<u8>)> = (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect();
    if format == "docx" {
        for (name, bytes) in &mut parts {
            if name == "word/document.xml" {
                let xml = String::from_utf8(bytes.clone()).unwrap()
                    .replace("<w:sectPr>", r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Table sentinel</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr><w:headerReference xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" w:type="default" r:id="rIdHeader"/>"#);
                *bytes = xml
                    .replace("<w:sectPr>", &format!("{DOCX_IMAGE}<w:sectPr>"))
                    .into_bytes();
            }
            if name == "[Content_Types].xml" {
                *bytes = String::from_utf8(bytes.clone()).unwrap().replace("</Types>", r#"<Default Extension="png" ContentType="image/png"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#).into_bytes();
            }
        }
        parts.extend([
            ("word/_rels/document.xml.rels".into(), br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdHeader" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdImage" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/test.png"/><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_vec()),
            ("word/header1.xml".into(), br#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Header sentinel</w:t></w:r></w:p></w:hdr>"#.to_vec()),
            ("word/styles.xml".into(), br#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#.to_vec()),
            ("word/media/test.png".into(), PNG.to_vec()),
        ]);
    } else {
        for (name, bytes) in &mut parts {
            if name == "content.xml" {
                *bytes = String::from_utf8(bytes.clone()).unwrap().replace("</office:text>", r#"<table:table xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" table:name="Regression"><table:table-column/><table:table-row><table:table-cell><text:p>Table sentinel</text:p></table:table-cell></table:table-row></table:table></office:text>"#).into_bytes();
            }
            if name == "META-INF/manifest.xml" {
                *bytes = String::from_utf8(bytes.clone()).unwrap().replace("</manifest:manifest>", r#"<manifest:file-entry manifest:full-path="Pictures/test.png" manifest:media-type="image/png"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>"#).into_bytes();
            }
        }
        parts.push(("Pictures/test.png".into(), PNG.to_vec()));
        parts.push(("styles.xml".into(), br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:styles><style:style style:name="Normal" style:family="paragraph"/></office:styles><office:master-styles><style:master-page style:name="Standard"><style:header><text:p>Header sentinel</text:p></style:header></style:master-page></office:master-styles></office:document-styles>"#.to_vec()));
    }
    if format == "odt" {
        for (name, bytes) in &mut parts {
            if name == "content.xml" {
                *bytes = String::from_utf8(bytes.clone())
                    .unwrap()
                    .replace("</office:text>", &format!("{ODT_IMAGE}</office:text>"))
                    .into_bytes();
            }
        }
    }
    package(
        &parts
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect::<Vec<_>>(),
    )
}
