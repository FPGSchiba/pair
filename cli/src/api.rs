//! The public face of the code, for the test agent: signatures and doc comments, no bodies.

use crate::git::{self, Scope};
use crate::project::Project;
use crate::Result;
use std::fs;
use syn::{parse_quote, Attribute, Fields, ImplItem, Item, TraitItem, Visibility};

pub fn show(project: &Project, filter: Option<&String>) -> Result<()> {
    let mut shown = false;
    for path in git::files(&project.root, Scope::Rust)? {
        let source = path.starts_with("src/") || path.contains("/src/");
        if !path.ends_with(".rs") || !source || filter.is_some_and(|f| !path.contains(f.as_str())) {
            continue;
        }
        let text = fs::read_to_string(project.root.join(&path)).unwrap_or_default();
        match public(&text) {
            Ok(text) if text.trim().is_empty() => {}
            Ok(text) => {
                println!("// ===== {path}\n{text}");
                shown = true;
            }
            Err(error) => println!("// ===== {path}: cannot be read right now: {error}"),
        }
    }
    if !shown {
        println!("No public items found.");
    }
    Ok(())
}

fn public(text: &str) -> syn::Result<String> {
    let mut file = syn::parse_file(text)?;
    file.shebang = None;
    file.attrs.retain(is_doc);
    file.items = items(file.items);
    Ok(prettyplease::unparse(&file))
}

fn is_doc(attr: &Attribute) -> bool {
    attr.path().is_ident("doc")
}

fn is_useful(attr: &Attribute) -> bool {
    ["doc", "derive", "must_use", "non_exhaustive", "default"]
        .iter()
        .any(|n| attr.path().is_ident(n))
}

fn is_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string() == "test")
    })
}

fn is_public(vis: &Visibility) -> bool {
    matches!(vis, Visibility::Public(_))
}

fn items(items: Vec<Item>) -> Vec<Item> {
    items.into_iter().filter_map(item).collect()
}

fn item(item: Item) -> Option<Item> {
    Some(match item {
        Item::Fn(mut f) if is_public(&f.vis) => {
            f.attrs.retain(is_useful);
            f.block = parse_quote!({});
            Item::Fn(f)
        }
        Item::Struct(mut s) if is_public(&s.vis) => {
            s.attrs.retain(is_useful);
            hide_private(&mut s.fields);
            Item::Struct(s)
        }
        Item::Enum(mut e) if is_public(&e.vis) => {
            e.attrs.retain(is_useful);
            Item::Enum(e)
        }
        Item::Trait(mut t) if is_public(&t.vis) => {
            t.attrs.retain(is_useful);
            for item in &mut t.items {
                if let TraitItem::Fn(f) = item {
                    f.default = f.default.is_some().then(|| parse_quote!({}));
                }
            }
            Item::Trait(t)
        }
        Item::Impl(mut i) => {
            i.attrs.retain(is_useful);
            let of_trait = i.trait_.is_some();
            i.items = i
                .items
                .into_iter()
                .filter_map(|item| match item {
                    ImplItem::Fn(mut f) if of_trait || is_public(&f.vis) => {
                        f.attrs.retain(is_useful);
                        f.block = parse_quote!({});
                        Some(ImplItem::Fn(f))
                    }
                    ImplItem::Const(c) if of_trait || is_public(&c.vis) => Some(ImplItem::Const(c)),
                    ImplItem::Type(t) => Some(ImplItem::Type(t)),
                    _ => None,
                })
                .collect();
            if i.items.is_empty() && !of_trait {
                return None;
            }
            Item::Impl(i)
        }
        Item::Mod(mut m) if is_public(&m.vis) && !is_test(&m.attrs) => {
            m.content = m.content.map(|(brace, inner)| (brace, items(inner)));
            Item::Mod(m)
        }
        Item::Const(c) if is_public(&c.vis) => Item::Const(c),
        Item::Static(s) if is_public(&s.vis) => Item::Static(s),
        Item::Type(t) if is_public(&t.vis) => Item::Type(t),
        Item::Use(u) if is_public(&u.vis) => Item::Use(u),
        _ => return None,
    })
}

fn hide_private(fields: &mut Fields) {
    match fields {
        Fields::Named(f) => {
            f.named = std::mem::take(&mut f.named)
                .into_iter()
                .filter(|f| is_public(&f.vis))
                .collect()
        }
        // A tuple struct with private parts can't be built from outside, so show none of them.
        Fields::Unnamed(f) if f.unnamed.iter().any(|f| !is_public(&f.vis)) => f.unnamed.clear(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_and_private_parts_are_hidden() {
        let shown = public("/// A queue.\npub struct Q { inner: SECRET, pub open: u8 }\nimpl Q {\n /// Takes one.\n pub fn pop(&self) -> u8 { hidden_call() }\n fn helper() {}\n}\nfn private() {}\n#[cfg(test)] mod tests { }").unwrap();
        for text in [
            "A queue",
            "pub open: u8",
            "Takes one",
            "pub fn pop(&self) -> u8",
        ] {
            assert!(shown.contains(text), "{text} missing in {shown}");
        }
        for text in ["SECRET", "hidden_call", "helper", "private", "tests"] {
            assert!(!shown.contains(text), "{text} leaked in {shown}");
        }
    }
}
