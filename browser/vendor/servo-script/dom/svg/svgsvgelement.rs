/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use atomic_refcell::AtomicRefCell;
use base64::Engine as _;
use cssparser::Parser;
use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix, QualName, local_name, ns};
use js::context::{JSContext, NoGC};
use js::rust::HandleObject;
use layout_api::SVGElementData;
use servo_arc::Arc as ServoArc;
use servo_url::ServoUrl;
use style::attr::{AttrValue, parse_double};
use style::parser::ParserContext;
use style::properties::{ComputedValues, LonghandId, PropertyDeclarationId};
use style::str::char_is_whitespace;
use style::stylesheets::Origin;
use style::values::generics::svg::SVGPaintKind;
use style::values::specified::LengthPercentage;
use stylo_atoms::Atom;
use style_traits::{ParsingMode, ToCss};
use uuid::Uuid;
use xml5ever::serialize::TraversalScope;

use crate::dom::bindings::codegen::Bindings::DocumentBinding::DocumentMethods;
use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{DomRoot, LayoutDom};
use crate::dom::bindings::str::DOMString;
use crate::dom::console::Console;
use crate::dom::document::Document;
use crate::dom::element::attributes::storage::AttrRef;
use crate::dom::element::{
    AttributeMutation, CustomElementCreationMode, Element, ElementCreator,
};
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::node::{
    ChildrenMutation, CloneChildrenFlag, Node, NodeDamage, NodeTraits, UnbindContext,
};
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svggraphicselement::SVGGraphicsElement;

#[dom_struct]
pub(crate) struct SVGSVGElement {
    svggraphicselement: SVGGraphicsElement,
    #[no_trace]
    uuid: Uuid,
    viewbox_ratio: Cell<Option<f32>>,
    // The XML source of subtree rooted at this SVG element, serialized into
    // a base64 encoded `data:` url. This is cached to avoid recomputation
    // on each layout and must be invalidated when the subtree changes.
    #[no_trace]
    cached_serialized_data_url: AtomicRefCell<Option<Result<ServoUrl, ()>>>,
    /// meowrust: the styles that were written into it.
    #[no_trace]
    #[ignore_malloc_size_of = "They belong to the elements"]
    serialized_styles: RefCell<Vec<ServoArc<ComputedValues>>>,
    /// meowrust: names that the drawing uses and the page does not have, or not yet.
    #[no_trace]
    missing: RefCell<Vec<Atom>>,
}

impl SVGSVGElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGSVGElement {
        SVGSVGElement {
            svggraphicselement: SVGGraphicsElement::new_inherited(local_name, prefix, document),
            uuid: Uuid::new_v4(),
            viewbox_ratio: Default::default(),
            cached_serialized_data_url: Default::default(),
            serialized_styles: Default::default(),
            missing: Default::default(),
        }
    }

    #[cfg_attr(crown, allow(crown::unrooted_must_root))]
    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGSVGElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGSVGElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }

    pub(crate) fn serialize_and_cache_subtree(&self, cx: &mut js::context::JSContext) {
        let document_fragment = self.owner_document().CreateDocumentFragment(cx);
        let cloned_node = Node::clone(
            cx,
            self.upcast(),
            None,
            CloneChildrenFlag::CloneChildren,
            None,
        );
        if document_fragment
            .upcast::<Node>()
            .AppendChild(cx, &cloned_node)
            .is_err()
        {
            error!("Unable to clone SVG tree");
            *self.cached_serialized_data_url.borrow_mut() = Some(Err(()));
            return;
        }

        self.write_styles_into(cx, &cloned_node);
        self.process_use_elements(cx, &cloned_node);
        Self::leave_out_what_is_not_xml(cx, &cloned_node);
        self.take_out_html(cx, &cloned_node);

        let Ok(xml_source) = cloned_node.xml_serialize(TraversalScope::IncludeNode) else {
            *self.cached_serialized_data_url.borrow_mut() = Some(Err(()));
            return;
        };

        if let Some(url) = Self::data_url(xml_source.into()) {
            *self.cached_serialized_data_url.borrow_mut() = Some(Ok(url));
        }
    }

    fn data_url(xml_source: String) -> Option<ServoUrl> {
        let base64_encoded_source = base64::engine::general_purpose::STANDARD.encode(xml_source);
        let data_url = format!("data:image/svg+xml;base64,{base64_encoded_source}");
        ServoUrl::parse(&data_url)
            .inspect_err(|error| error!("Unable to parse serialized SVG data url: {error}"))
            .ok()
    }

    /// meowrust: HTML in a drawing (`<foreignObject>`) is not for the painter: servo-layout lays it over the picture. What its
    /// `mask` names is made a picture of its own, which cuts out the box.
    /// shortcut: the content lies above all of the drawing, and only direct children of `<svg>` are shown.
    fn take_out_html(&self, cx: &mut JSContext, copy: &Node) {
        let html = |node: &Node| {
            let mut found: Vec<_> = node.children().filter_map(DomRoot::downcast::<SVGElement>).collect();
            found.retain(|child| {
                *child.upcast::<Element>().local_name() == local_name!("foreignObject")
            });
            found
        };
        for html in html(copy) {
            html.upcast::<Node>().remove_self(cx);
        }
        let mut masks = HashMap::new();
        for html in html(self.upcast()) {
            let value = |name| html.upcast::<Element>().get_string_attribute(&name).str().to_owned();
            let number = |name| value(name).trim().parse::<f32>().ok().filter(|n| n.is_finite());
            let mask = (|| {
                let mask = value(local_name!("mask"));
                let name = Self::name_in_url(&mask)?;
                if self.missing.borrow().iter().any(|missing| **missing == *name) {
                    return None;
                }
                let (w, h) = (number(local_name!("width"))?, number(local_name!("height"))?);
                let x = number(local_name!("x")).unwrap_or_default();
                let y = number(local_name!("y")).unwrap_or_default();
                let mask = masks
                    .entry(name.to_owned())
                    .or_insert_with(|| Self::with_all_it_uses(copy, name));
                let mask = mask.as_ref()?;
                Self::data_url(format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}"><defs>{mask}</defs><rect x="{x}" y="{y}" width="{w}" height="{h}" mask="url(#{name})"/></svg>"##,
                ))
            })();
            html.set_mask(cx.no_gc(), mask);
        }
    }

    /// The part of a drawing with this name, the parts it uses and the drawing's own style sheets. Not the whole drawing: each
    /// change of that made another mask picture, and all of them stayed in memory until the page was closed.
    /// shortcut: what the part inherits from a group around it is lost; write the group's attributes too when a page needs that.
    fn with_all_it_uses(drawing: &Node, name: &str) -> Option<String> {
        let (mut named, mut text) = (HashMap::new(), String::new());
        let serialize = |element: &Element| {
            let node = element.upcast::<Node>();
            Some(String::from(node.xml_serialize(TraversalScope::IncludeNode).ok()?))
        };
        let nodes = drawing.traverse_preorder(ShadowIncluding::No);
        for element in nodes.filter_map(DomRoot::downcast::<Element>) {
            if *element.namespace() == ns!(svg) && *element.local_name() == local_name!("style") {
                text.push_str(&serialize(&element)?);
            }
            let id = element.get_string_attribute(&local_name!("id"));
            named.entry(id.str().to_owned()).or_insert(element);
        }
        let mut parts = vec![named.remove(name)?];
        let mut written = 0;
        while let Some(part) = parts.get(written).cloned() {
            let is_in_part = |other: &DomRoot<Element>| {
                other.upcast::<Node>().is_inclusive_ancestor_of(part.upcast())
            };
            if !parts[..written].iter().any(is_in_part) {
                let part = serialize(&part)?;
                for used in part.split('#').skip(1) {
                    let used = used.split([')', '"', '\'', '&']).next().unwrap_or_default();
                    parts.extend(named.remove(used));
                }
                text.push_str(&part);
            }
            written += 1;
        }
        Some(text)
    }

    /// `name`, of `url(#name)`.
    fn name_in_url(value: &str) -> Option<&str> {
        let name = value.trim().strip_prefix("url(")?.strip_suffix(')')?;
        let name = name.trim_matches(['"', '\'', ' ']).strip_prefix('#')?;
        (!name.contains(['"', '&', '<'])).then_some(name)
    }

    /// meowrust: one fault in the XML and nothing is drawn. The serializer writes `xmlns` itself, so the page's own would be
    /// there twice. HTML also allows names that XML does not: `@click`, or `x-on:click` with a prefix that nothing declares.
    fn leave_out_what_is_not_xml(cx: &mut JSContext, root_node: &Node) {
        let mut declared = vec!["xml".to_owned(), "xmlns".to_owned()];
        for node in root_node.traverse_preorder(ShadowIncluding::No) {
            let Some(element) = node.downcast::<Element>() else {
                continue;
            };
            for attr in element.attrs().borrow().iter() {
                if *attr.namespace() == ns!(xmlns) {
                    declared.push(attr.local_name().to_string());
                } else if let Some(prefix) = attr.local_name().strip_prefix("xmlns:") {
                    declared.push(prefix.to_owned());
                }
            }
            while element
                .remove_first_matching_attribute(cx, |attr| {
                    let name = &**attr.local_name();
                    let prefix = name.split_once(':').map(|(prefix, _)| prefix);
                    name == "xmlns" ||
                        *attr.namespace() == ns!() &&
                            (!name.starts_with(|c: char| c.is_alphabetic() || c == '_') ||
                                prefix.is_some_and(|prefix| !declared.iter().any(|d| d == prefix)))
                })
                .is_some()
            {}
        }
    }

    /// meowrust: the page's style sheets, variables and text colour do not reach the painter, which gets a file of its own. So
    /// each element's style is written into its copy. After servo PR 50891.
    /// shortcut: elements deeper than the children of `<svg>` have no style, since `servo.css` hides the children, and keep their
    /// attributes only; take servo PR 50672 (it changes servo-layout) when drawings show that.
    fn write_styles_into(&self, cx: &mut JSContext, copy: &Node) {
        const PROPERTIES: [LonghandId; 20] = [
            LonghandId::Color,
            LonghandId::Fill,
            LonghandId::FillOpacity,
            LonghandId::FillRule,
            LonghandId::Stroke,
            LonghandId::StrokeWidth,
            LonghandId::StrokeLinecap,
            LonghandId::StrokeLinejoin,
            LonghandId::StrokeDasharray,
            LonghandId::StrokeDashoffset,
            LonghandId::StrokeMiterlimit,
            LonghandId::StrokeOpacity,
            LonghandId::Visibility,
            LonghandId::Opacity,
            LonghandId::FontFamily,
            LonghandId::FontSize,
            LonghandId::FontStyle,
            LonghandId::FontWeight,
            LonghandId::LetterSpacing,
            LonghandId::WordSpacing,
        ];
        *self.serialized_styles.borrow_mut() = self.styles();
        // Only the painter reads a `<style>` in the drawing, and it takes a `style` attribute before that, but not the attributes.
        let has_own_sheet = copy.traverse_preorder(ShadowIncluding::No).any(|node| {
            node.downcast::<Element>().is_some_and(|element| {
                *element.namespace() == ns!(svg) && *element.local_name() == local_name!("style")
            })
        });

        let elements = self.upcast::<Node>().traverse_preorder(ShadowIncluding::No);
        let copies: Vec<_> = copy.traverse_preorder(ShadowIncluding::No).collect();
        for (element, copy) in elements.zip(copies) {
            let (Some(element), Some(copy)) =
                (element.downcast::<Element>(), copy.downcast::<Element>())
            else {
                continue;
            };
            let Some(style) = element.style_without_reflow() else {
                continue;
            };
            if *element.namespace() != ns!(svg) {
                continue;
            }
            let mut written = copy
                .get_string_attribute(&local_name!("style"))
                .str()
                .to_owned();
            for property in PROPERTIES {
                let name = property.name();
                let attribute = LocalName::from(name);
                // The outer element's own is applied where the finished picture is drawn. A font named by an attribute is not in
                // the style, nor that of the outer element in the style of what is in it.
                if property == LonghandId::Opacity && element.is::<SVGSVGElement>() ||
                    (name.starts_with("font-") || name.ends_with("-spacing")) &&
                        (element.has_attribute(&attribute) ||
                            self.upcast::<Element>().has_attribute(&attribute))
                {
                    continue;
                }
                let paint = match property {
                    LonghandId::Fill => Some(style.get_inherited_svg().fill.kind.clone()),
                    LonghandId::Stroke => Some(style.get_inherited_svg().stroke.kind.clone()),
                    _ => None,
                };
                // The painter knows only the old ways to write a colour.
                let color = match paint {
                    Some(SVGPaintKind::Color(color)) => Some(style.resolve_color(&color)),
                    _ if property == LonghandId::Color => Some(style.get_inherited_text().color.clone()),
                    _ => None,
                };
                let value = match color {
                    Some(color) => color.into_srgb_legacy().to_css_string(),
                    None => {
                        let value = style
                            .computed_value_to_string(PropertyDeclarationId::Longhand(property));
                        // An address in full, where the painter looks for a name in the same file.
                        match (value.strip_prefix("url("), value.rfind('#')) {
                            (Some(_), Some(name)) => {
                                format!("url({}", value[name..].replacen('"', "", 1))
                            },
                            (Some(_), None) => continue,
                            _ => value,
                        }
                    },
                };
                let is_in_style = || {
                    let mut names = written.split(';').filter_map(|entry| entry.split_once(':'));
                    names.any(|(own, _)| own.trim().eq_ignore_ascii_case(name))
                };
                if value.is_empty() {
                    continue;
                }
                if has_own_sheet && !is_in_style() {
                    copy.set_attribute(cx, &attribute, AttrValue::String(value));
                } else {
                    // Not in front of the first one: the painter reads nothing after an empty entry.
                    if !written.is_empty() && !written.trim_end().ends_with(';') {
                        written.push(';');
                    }
                    written.push_str(&format!("{name}:{value};"));
                }
            }
            copy.set_attribute(cx, &local_name!("style"), AttrValue::String(written));
        }
    }

    fn styles(&self) -> Vec<ServoArc<ComputedValues>> {
        self.upcast::<Node>()
            .traverse_preorder(ShadowIncluding::No)
            .filter_map(|node| node.downcast::<Element>()?.style_without_reflow())
            .collect()
    }

    /// meowrust: after a layout. A colour can change from outside, like that of an icon in a button under the mouse.
    pub(crate) fn redraw_if_restyled(&self, cx: &mut JSContext) {
        let document = self.owner_document();
        let missing = self.missing.borrow().clone();
        if missing.iter().any(|name| document.get_element_by_id(cx.no_gc(), name).is_some()) {
            self.content_changed(cx.no_gc());
            return;
        }
        let old = self.cached_serialized_data_url.borrow().clone();
        let styles = self.styles();
        let same = {
            let written = self.serialized_styles.borrow();
            written.len() == styles.len() &&
                written.iter().zip(&styles).all(|(a, b)| ServoArc::ptr_eq(a, b))
        };
        if same || old.is_none() {
            return;
        }
        self.serialize_and_cache_subtree(cx);
        let new = self.cached_serialized_data_url.borrow().clone();
        if new != old {
            *self.cached_serialized_data_url.borrow_mut() = old;
            self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
            *self.cached_serialized_data_url.borrow_mut() = new;
        }
    }

    pub(crate) fn is_drawn_from(&self, url: &ServoUrl) -> bool {
        matches!(&*self.cached_serialized_data_url.borrow(), Some(Ok(own)) if own == url)
    }

    /// meowrust: something in the drawing changed.
    pub(crate) fn content_changed(&self, no_gc: &NoGC) {
        if self.cached_serialized_data_url.borrow().is_some() {
            self.invalidate_cached_serialized_subtree_and_rasterization_result(no_gc);
        }
    }

    /// meowrust: parts of other drawings go into a `<defs>`, for they are not drawn by themselves. Each is brought in once: with a
    /// part that uses itself this went on until the memory was full.
    fn process_use_elements(&self, cx: &mut JSContext, root_node: &Node) {
        self.missing.borrow_mut().clear();
        let mut names = HashSet::new();
        let mut parts = vec![DomRoot::from_ref(root_node)];
        let mut looked_through = 0;
        while let Some(part) = parts.get(looked_through).cloned() {
            looked_through += 1;
            for node in part.traverse_preorder(ShadowIncluding::No) {
                let Some(element) = node.downcast::<Element>() else {
                    continue;
                };
                let mut used: Vec<Atom> = Vec::new();
                if element.local_name() == &local_name!("use") {
                    let href = element.get_string_attribute(&local_name!("href"));
                    used.extend(href.str().strip_prefix("#").map(Atom::from));
                }
                // Masks too. Discord keeps those of all its avatars in one drawing.
                let mask = element.get_string_attribute(&local_name!("mask"));
                used.extend(Self::name_in_url(&mask.str()).map(Atom::from));
                for name in used {
                    if names.insert(name.clone()) {
                        parts.extend(self.part_of_another_drawing(cx, name));
                    }
                }
            }
        }
        if parts.len() == 1 {
            return;
        }
        let defs = Element::create(
            cx,
            QualName::new(None, ns!(svg), local_name!("defs")),
            None,
            &self.owner_document(),
            ElementCreator::ScriptCreated,
            CustomElementCreationMode::Synchronous,
            None,
        );
        for part in &parts[1..] {
            let _ = defs.upcast::<Node>().AppendChild(cx, part);
        }
        let _ = root_node.AppendChild(cx, defs.upcast());
    }

    fn part_of_another_drawing(&self, cx: &mut JSContext, name: Atom) -> Option<DomRoot<Node>> {
        let document = self.upcast::<Node>().owner_doc();
        let Some(referenced_element) = document.get_element_by_id(cx.no_gc(), &name) else {
            self.missing.borrow_mut().push(name);
            return None;
        };
        let referenced_node = referenced_element.upcast::<Node>();

        // Don't use this node if it doesn't have an `<svg>` ancestor.
        if !referenced_node
            .inclusive_ancestors_unrooted(cx.no_gc(), ShadowIncluding::No)
            .any(|ancestor| ancestor.is::<SVGSVGElement>())
        {
            return None;
        };

        // Don't use this node if it already exists within the same `<svg>` element.
        if referenced_node
            .inclusive_ancestors_unrooted(cx.no_gc(), ShadowIncluding::No)
            .any(|ancestor| *ancestor == self.upcast())
        {
            return None;
        };

        Some(Node::clone(
            cx,
            referenced_node,
            None,
            CloneChildrenFlag::CloneChildren,
            None,
        ))
    }

    fn invalidate_cached_serialized_subtree_and_rasterization_result(&self, no_gc: &NoGC) {
        let owner_window = self.owner_window();
        owner_window
            .image_cache()
            .evict_rasterized_image(&self.uuid);
        if let Some(Ok(url)) = &*self.cached_serialized_data_url.borrow() {
            // meowrust: the layout asks the image cache again, for others that look the same too: their picture may be gone.
            owner_window.layout_mut().remove_cached_image(url);
            if !owner_window.another_drawing_shows(self, url) {
                owner_window.image_cache().evict_completed_image(
                    url,
                    owner_window.origin().immutable(),
                    &None,
                );
            }
        }

        *self.cached_serialized_data_url.borrow_mut() = None;
        self.upcast::<Node>().dirty(no_gc, NodeDamage::Other);
    }

    /// <https://www.w3.org/TR/SVG11/coords.html#ViewBoxAttribute>
    pub fn ratio_from_view_box(&self, view_box: Option<&DOMString>) -> Option<f32> {
        let view_box = view_box?;

        let view_box_str = view_box.str();
        let mut iter = view_box_str
            .split(|c| char_is_whitespace(c) || c == ',')
            .filter(|part| !part.is_empty());
        let _min_x = iter.next().and_then(|string| parse_double(string).ok())?;
        let _min_y = iter.next().and_then(|string| parse_double(string).ok())?;

        let width = iter.next().and_then(|string| parse_double(string).ok())?;
        if width == 0f64 {
            return None;
        }
        let height = iter.next().and_then(|string| parse_double(string).ok())?;
        if height == 0f64 {
            return None;
        }
        if width < 0f64 || height < 0f64 {
            Console::error_to_console(
                &self.global(),
                "ViewBox does not have valid dimension".into(),
            );
            return None;
        }

        if iter.next().is_none() {
            Some(width as f32 / height as f32)
        } else {
            None
        }
    }
}

impl<'dom> LayoutDom<'dom, SVGSVGElement> {
    pub(crate) fn data(self) -> SVGElementData<'dom> {
        let svg_id = self.unsafe_get().uuid;
        let element = self.upcast::<Element>();
        let width = element.get_attr_for_layout(&ns!(), &local_name!("width"));
        let height = element.get_attr_for_layout(&ns!(), &local_name!("height"));
        let view_box_ratio = self.unsafe_get().viewbox_ratio.get();
        SVGElementData {
            source: self
                .unsafe_get()
                .cached_serialized_data_url
                .borrow()
                .clone(),
            width,
            height,
            view_box_ratio,
            svg_id,
        }
    }
}

impl VirtualMethods for SVGSVGElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGGraphicsElement>() as &dyn VirtualMethods)
    }

    fn attribute_mutated(
        &self,
        cx: &mut js::context::JSContext,
        attr: AttrRef<'_>,
        mutation: AttributeMutation,
    ) {
        self.super_type()
            .unwrap()
            .attribute_mutated(cx, attr, mutation);

        self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
    }

    fn attribute_affects_presentational_hints(&self, attr: AttrRef<'_>) -> bool {
        match attr.local_name() {
            &local_name!("width") | &local_name!("height") => true,
            _ => self
                .super_type()
                .unwrap()
                .attribute_affects_presentational_hints(attr),
        }
    }

    fn parse_plain_attribute(&self, name: &LocalName, value: DOMString) -> AttrValue {
        match *name {
            local_name!("width") | local_name!("height") => {
                let value = &value.str();
                let parser = &mut Parser::new(value);
                let doc = self.owner_document();
                let url = doc.url().into_url().into();
                let context = ParserContext::new(
                    Origin::Author,
                    &url,
                    None,
                    ParsingMode::ALLOW_UNITLESS_LENGTH,
                    doc.quirks_mode(),
                    /* namespaces = */ Default::default(),
                    None,
                    None,
                    /* attr_taint = */ Default::default(),
                );
                let val = LengthPercentage::parse_quirky(
                    &context,
                    parser,
                    style::values::specified::AllowQuirks::Always,
                );
                AttrValue::LengthPercentage(value.to_string(), val.ok())
            },

            local_name!("viewBox") => {
                let viewbox_ratio = self.ratio_from_view_box(Some(&value));
                self.viewbox_ratio.set(viewbox_ratio);
                self.super_type()
                    .unwrap()
                    .parse_plain_attribute(name, value)
            },
            _ => self
                .super_type()
                .unwrap()
                .parse_plain_attribute(name, value),
        }
    }

    fn children_changed(&self, cx: &mut JSContext, mutation: &ChildrenMutation) {
        if let Some(super_type) = self.super_type() {
            super_type.children_changed(cx, mutation);
        }

        self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
    }

    fn unbind_from_tree(&self, cx: &mut js::context::JSContext, context: &UnbindContext<'_>) {
        if let Some(s) = self.super_type() {
            s.unbind_from_tree(cx, context);
        }

        self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
    }
}
