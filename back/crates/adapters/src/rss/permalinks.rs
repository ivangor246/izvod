use anyhow::Result;
use quick_xml::encoding::DecodingReader;
use quick_xml::events::Event;
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::{NsReader, XmlVersion};

enum Element {
    Rss,
    Channel,
    Item { permalink: bool },
    Other,
}

// feed-rs retains the GUID text in entry.id but drops its isPermaLink attribute.
pub(super) fn item_flags(document: &[u8]) -> Result<Vec<bool>> {
    let mut reader = NsReader::from_reader(DecodingReader::new(document));
    reader.config_mut().expand_empty_elements = true;
    let mut buffer = Vec::new();
    let mut path = Vec::new();
    let mut flags = Vec::new();
    loop {
        let (namespace, event) = reader.read_resolved_event_into(&mut buffer)?;
        match event {
            Event::Decl(declaration) => {
                if let Some(encoding) = declaration.encoder() {
                    reader.get_mut().set_encoding(encoding);
                }
            }
            Event::Start(tag) => {
                let rss = matches!(
                    namespace,
                    ResolveResult::Unbound | ResolveResult::Bound(Namespace("http://purl.org/rss/1.0/"))
                );
                let element = match (path.last_mut(), tag.local_name().as_ref()) {
                    (None, "rss") => Element::Rss,
                    (Some(Element::Rss), "channel") => Element::Channel,
                    (Some(Element::Channel), "item") if rss => Element::Item { permalink: false },
                    (Some(Element::Item { permalink }), "guid") if rss => {
                        *permalink = match tag.try_get_attribute("isPermaLink")? {
                            Some(attr) => attr.normalized_value(XmlVersion::Explicit1_0)? == "true",
                            None => true,
                        };
                        Element::Other
                    }
                    _ => Element::Other,
                };
                path.push(element);
            }
            Event::End(_) => match path.pop() {
                Some(Element::Item { permalink }) => flags.push(permalink),
                Some(Element::Channel) => break,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(flags)
}
