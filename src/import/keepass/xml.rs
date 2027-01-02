//! The contents: an XML document, in which the values marked as protected are encrypted once more.

use super::damaged;
use super::stream::Protection;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use roxmltree::{Document, Node, NodeId, ParsingOptions};
use std::collections::HashMap;

/// The most parts in a document. A database of ten thousand entries with ten older versions each has about five million.
const MAX_NODES: u32 = 16_000_000;

/// Entities of its own are refused, as the library does unless told otherwise.
pub(super) fn parse(text: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    Document::parse_with_options(text, options).map_err(|_| damaged())
}

/// The first element called `name` in `node`.
pub(super) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.has_tag_name(name))
}

/// Every element called `name` in `node`.
pub(super) fn children<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| n.has_tag_name(name))
}

/// The element at the end of a path of names.
pub(super) fn at<'a, 'i>(node: Node<'a, 'i>, path: &[&str]) -> Option<Node<'a, 'i>> {
    path.iter().try_fold(node, |node, name| child(node, name))
}

pub(super) fn is_true(node: Node, attribute: &str) -> bool {
    node.attribute(attribute)
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

pub(super) fn base64(text: &str) -> Option<Vec<u8>> {
    let text: String = text.split_ascii_whitespace().collect();
    B64.decode(text).ok()
}

/// A document with its protected values in clear.
pub(super) struct Clear<'a, 'i> {
    pub root: Node<'a, 'i>,
    values: HashMap<NodeId, Vec<u8>>,
}

impl<'a, 'i> Clear<'a, 'i> {
    /// Each value goes through the stream after all those before it, whatever it belongs to: none can be skipped.
    pub fn of(doc: &'a Document<'i>, protection: &Protection) -> Result<Self, String> {
        let mut stream = protection.start()?;
        let mut values = HashMap::new();
        for node in doc.descendants().filter(|n| n.is_element() && is_true(*n, "Protected")) {
            let mut value = base64(node.text().unwrap_or("")).ok_or_else(damaged)?;
            stream.apply(&mut value)?;
            values.insert(node.id(), value);
        }
        let root = doc.root_element();
        Ok(Clear { root, values })
    }

    pub fn text(&self, node: Node) -> String {
        match self.values.get(&node.id()) {
            Some(clear) => String::from_utf8_lossy(clear).into_owned(),
            None => node.text().unwrap_or("").into(),
        }
    }

    /// The text of the element `name` in `node`, or nothing.
    pub fn text_in(&self, node: Node, name: &str) -> String {
        child(node, name).map(|n| self.text(n)).unwrap_or_default()
    }

    /// A value that stands for bytes.
    pub fn bytes(&self, node: Node) -> Option<Vec<u8>> {
        match self.values.get(&node.id()) {
            Some(clear) => Some(clear.clone()),
            None => base64(node.text().unwrap_or("")),
        }
    }
}
