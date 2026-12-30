"""Offline fixture check. Pass the OASIS document and manifest RNG files, in order.
Requires lxml. This checks XML validity separately from model/rendering assertions.
"""
import argparse
from pathlib import Path
from zipfile import ZIP_STORED, ZipFile

from lxml import etree


def validate(document_schema, manifest_schema, version):
    parser = etree.XMLParser(resolve_entities=False, no_network=True)
    document = etree.RelaxNG(etree.parse(document_schema, parser))
    manifest = etree.RelaxNG(etree.parse(manifest_schema, parser))
    with ZipFile(Path(__file__).with_name("field-notes.odt")) as archive:
        first = archive.infolist()[0]
        if first.filename != "mimetype" or first.compress_type != ZIP_STORED or first.extra:
            raise ValueError("Invalid ODF mimetype entry")
        mime = archive.read(first).decode("ascii")
        if mime != "application/vnd.oasis.opendocument.text":
            raise ValueError(mime)
        for part in ("META-INF/manifest.xml", "styles.xml", "content.xml"):
            root = etree.fromstring(archive.read(part), parser)
            is_manifest = part.startswith("META-INF/")
            # The same feature set is valid in 1.2. Only change version declarations
            # in memory, never rewrite content to make it pass a schema.
            if version == "1.2":
                key = "{%s}version" % etree.QName(root).namespace
                for node in root.iter():
                    if key in node.attrib:
                        node.set(key, version)
            (manifest if is_manifest else document).assertValid(root)
            if is_manifest:
                ns = "{%s}" % etree.QName(root).namespace
                entries = {e.get(ns+"full-path"): e.get(ns+"media-type") for e in root}
                if entries.get("/") != mime or set(archive.namelist()[2:]) != set(entries) - {"/"}:
                    raise ValueError("Manifest and fixture inventory differ")
            print(version, part, "OK")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("document_schema")
    args.add_argument("manifest_schema")
    args.add_argument("--version", choices=("1.2", "1.3"), default="1.3")
    validate(**vars(args.parse_args()))
