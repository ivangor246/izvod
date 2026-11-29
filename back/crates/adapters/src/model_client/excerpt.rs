use std::borrow::Cow;
use std::sync::LazyLock;

use scraper::{Html, Selector};

static SKIP: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("head,script,style,template,noscript,nav,footer,svg,[hidden],[aria-hidden=true]").unwrap()
});
static ROOTS: LazyLock<[Selector; 3]> =
    LazyLock::new(|| ["article", "main", "body"].map(|selector| Selector::parse(selector).unwrap()));

pub(super) fn clip(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes.min(text.len()))]
}

pub(super) fn article_text(body: &str, limit: usize) -> Cow<'_, str> {
    let has_tag = body
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'<' && (pair[1].is_ascii_alphabetic() || matches!(pair[1], b'!' | b'/')));
    if !has_tag || !body.contains('>') {
        return clip(body, limit).into();
    }
    let mut document = Html::parse_document(body);
    let skipped: Vec<_> = document.select(&SKIP).map(|element| element.id()).collect();
    if skipped.contains(&document.root_element().id()) {
        return "".into();
    }
    for id in skipped {
        document.tree.get_mut(id).unwrap().detach();
    }
    let html = document.root_element();
    let root = ROOTS
        .iter()
        .find_map(|selector| html.select(selector).next())
        .unwrap_or(html);
    let mut excerpt = String::new();
    for part in root.text().map(str::trim).filter(|part| !part.is_empty()) {
        if !excerpt.is_empty() {
            excerpt.push(' ');
        }
        let remaining = limit - excerpt.len();
        excerpt.push_str(clip(part, remaining));
        if part.len() >= remaining {
            break;
        }
    }
    excerpt.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY_LIMIT: usize = 16 * 1024;

    #[test]
    fn reads_article_text_after_large_scripts_and_skips_hidden_markup() {
        let html = format!(
            "<head><script>{}</script></head><body><nav><article>Menu</article></nav>
            <article><p>First &amp; second</p><div hidden>Skip</div><p>Last</p></article></body>",
            "x".repeat(BODY_LIMIT)
        );
        assert_eq!(article_text(&html, BODY_LIMIT), "First & second Last");
    }

    #[test]
    fn clips_without_splitting_utf8_and_keeps_plain_text() {
        assert_eq!(clip("今朝", 4), "今");
        assert_eq!(article_text("1 < 2\n3 > 2", BODY_LIMIT), "1 < 2\n3 > 2");
    }
}
