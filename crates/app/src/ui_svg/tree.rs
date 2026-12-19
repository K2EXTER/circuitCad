//! The widgets' tree for the SVG's nesting: egui's AccessKit tree (on for the frame written, `App::ui`), read from its root while
//! the frame is still open (egui hands the tree to the platform only after the frame). Each node's place is its widget rectangle
//! (`read_response`, on its layer); a painted shape belongs to the innermost node of its layer that holds it.

use eframe::egui::{self, accesskit::Role, Id, LayerId, Rect};

pub(super) struct Node {
    pub name: String,
    /// A widget with no text of its own (one the app draws itself): named after the first text painted in it.
    pub unnamed: bool,
    pub rect: Rect,
    pub layer: Option<LayerId>,
    pub depth: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// The nodes, the root first (an index is a node's place in `nodes`).
pub(super) struct Tree {
    pub nodes: Vec<Node>,
}

/// The kind of a node in the layer's name: Japanese for the common ones, AccessKit's own word for the rest.
fn role_name(role: Role) -> String {
    match role {
        Role::Window => "窓".into(),
        Role::GenericContainer => "組".into(),
        Role::Button | Role::DefaultButton => "ボタン".into(),
        Role::CheckBox => "チェックボックス".into(),
        Role::RadioButton => "ラジオボタン".into(),
        Role::Label => "文字".into(),
        Role::Link => "リンク".into(),
        Role::TextInput | Role::MultilineTextInput | Role::SearchInput => "入力欄".into(),
        Role::SpinButton => "数値".into(),
        Role::Slider => "スライダー".into(),
        Role::ComboBox => "選択".into(),
        Role::Tab => "タブ".into(),
        Role::Image => "画像".into(),
        Role::ProgressIndicator => "進み具合".into(),
        Role::Switch => "切り替え".into(),
        Role::Grid => "表".into(),
        Role::ScrollView => "スクロール".into(),
        Role::Menu | Role::MenuBar => "メニュー".into(),
        Role::MenuItem => "メニューの項目".into(),
        Role::Tooltip => "説明".into(),
        Role::Unknown => "部品".into(),
        r => format!("{r:?}"),
    }
}

/// The name shown in Figma: the kind, and the text of the widget (cut short).
fn node_name(role: Role, text: Option<String>) -> String {
    let kind = role_name(role);
    match text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()) {
        Some(t) if t.chars().count() > 30 => format!("{kind}: {}…", t.chars().take(30).collect::<String>()),
        Some(t) => format!("{kind}: {t}"),
        None => kind,
    }
}

/// The tree of this frame, or None when AccessKit is off.
pub(super) fn read(ctx: &egui::Context) -> Option<Tree> {
    let mut nodes: Vec<Node> = vec![];
    let mut stack: Vec<(Id, Option<usize>)> = vec![(egui::accesskit_root_id(), None)];
    while let Some((id, parent)) = stack.pop() {
        let (role, text, children, bounds) = ctx.accesskit_node_builder(id, |n| (n.role(), n.label().or(n.value()).map(str::to_owned), n.children().to_vec(), n.bounds()))?;
        let (rect, layer) = match ctx.read_response(id) {
            Some(r) => (r.rect, Some(r.layer_id)),
            None => (bounds.map_or(Rect::NOTHING, |b| Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))), None),
        };
        let k = nodes.len();
        let depth = parent.map_or(0, |p| nodes[p].depth + 1);
        let unnamed = text.as_deref().is_none_or(|t| t.trim().is_empty()) && !matches!(role, Role::GenericContainer | Role::Window);
        nodes.push(Node { name: node_name(role, text), unnamed, rect, layer, depth, parent, children: vec![] });
        if let Some(p) = parent {
            nodes[p].children.push(k);
        }
        // reversed, so the first child is taken first and the children keep their order
        for c in children.iter().rev() {
            // SAFETY: not about memory; the node ids are egui ids turned into numbers (`Id::accesskit_id`), never 0
            #[expect(unsafe_code)]
            let child = unsafe { Id::from_high_entropy_bits(c.0) };
            stack.push((child, Some(k)));
        }
    }
    Some(Tree { nodes })
}

impl Tree {
    /// The innermost node of `layer` whose rectangle holds `bounds` (a pixel of slack), if any.
    pub fn owner(&self, layer: LayerId, bounds: Rect) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.layer == Some(layer) && n.rect.is_positive() && n.rect.expand(1.0).contains_rect(bounds))
            .max_by_key(|(i, n)| (n.depth, *i))
            .map(|(i, _)| i)
    }
}

/// The nested groups of one layer: `shapes[i]` is the SVG of the i-th shape painted, `owners[i]` its node. Each node with shapes
/// in or under it is a `<g>` named after it, its own shapes and its children's groups in paint order (a group at its first shape).
/// A node with no shape of its own and a single child group is left out (the child stands for it), so the plain rows and columns
/// of the layout do not pile up.
pub(super) fn nest(tree: &Tree, layer: LayerId, shapes: &[String], owners: &[Option<usize>]) -> String {
    let n = tree.nodes.len();
    // what each node holds: its own shapes, and whether anything under it is painted
    let mut own: Vec<Vec<usize>> = vec![vec![]; n];
    let mut used = vec![false; n];
    let mut first = vec![usize::MAX; n];
    let mut loose = vec![];
    for (i, o) in owners.iter().enumerate() {
        match o {
            Some(k) => {
                own[*k].push(i);
                let mut at = Some(*k);
                // up to the top of this layer (a window's node hangs from the root, which holds every layer)
                while let Some(a) = at.filter(|&a| tree.nodes[a].layer == Some(layer)) {
                    used[a] = true;
                    first[a] = first[a].min(i);
                    at = tree.nodes[a].parent;
                }
            }
            None => loose.push(i),
        }
    }
    // the tops of this layer: used nodes whose parent is not
    let tops: Vec<usize> = (0..n).filter(|&k| used[k] && tree.nodes[k].parent.is_none_or(|p| !used[p])).collect();
    let mut out = String::new();
    let mut items: Vec<(usize, Item)> = loose.iter().map(|&i| (i, Item::Shape(i))).collect();
    items.extend(tops.iter().map(|&k| (first[k], Item::Node(k))));
    items.sort_by_key(|(at, _)| *at);
    for (_, item) in items {
        write_item(&mut out, tree, shapes, &own, &used, &first, item);
    }
    out
}

#[derive(Clone, Copy)]
enum Item {
    Shape(usize),
    Node(usize),
}

fn write_item(out: &mut String, tree: &Tree, shapes: &[String], own: &[Vec<usize>], used: &[bool], first: &[usize], item: Item) {
    let k = match item {
        Item::Shape(i) => {
            out.push_str(&shapes[i]);
            return;
        }
        Item::Node(k) => k,
    };
    let kids: Vec<usize> = tree.nodes[k].children.iter().copied().filter(|&c| used[c]).collect();
    if own[k].is_empty() && kids.len() == 1 {
        write_item(out, tree, shapes, own, used, first, Item::Node(kids[0]));
        return;
    }
    let mut items: Vec<(usize, Item)> = own[k].iter().map(|&i| (i, Item::Shape(i))).collect();
    items.extend(kids.iter().map(|&c| (first[c], Item::Node(c))));
    items.sort_by_key(|(at, _)| *at);
    let r = tree.nodes[k].rect;
    let mut name = super::esc(&tree.nodes[k].name);
    if tree.nodes[k].unnamed
        && let Some(t) = first_text(&items, shapes)
    {
        name = format!("{name}: {t}");
    }
    out.push_str(&format!("<g id=\"{name} ({:.0}×{:.0})\">\n", r.width(), r.height()));
    for (_, item) in items {
        write_item(out, tree, shapes, own, used, first, item);
    }
    out.push_str("</g>\n");
}

/// The first text among a node's own shapes, as written in the SVG (already escaped), cut short.
fn first_text(items: &[(usize, Item)], shapes: &[String]) -> Option<String> {
    items.iter().find_map(|(_, it)| match it {
        Item::Shape(i) => {
            let s = &shapes[*i];
            let end = s.find("</text>")?;
            let t = &s[s[..end].rfind('>')? + 1..end];
            Some(if t.chars().count() > 30 { format!("{}…", t.chars().take(30).collect::<String>()) } else { t.to_string() })
        }
        Item::Node(_) => None,
    })
}
