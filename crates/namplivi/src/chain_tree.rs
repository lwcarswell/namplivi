//! The chain as a native tree: one item per node, its blocks at the first level (the root item is
//! hidden), a check box ticked when the node is active. The tree is brought up to date item by
//! item, never rebuilt, so the focus, the open branches and what the screen reader hears stay
//! put.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use namplivi_core::chain::{Chain, Node, NodeId};
use namplivi_core::log::LogKind;
use wxdragon::prelude::*;

use crate::{app_log, platform};

pub struct ChainTree {
    pub tree: TreeCtrl,
    root: TreeItemId,
    items: RefCell<HashMap<NodeId, TreeItemId>>,
    /// The chain given to the last `sync`: the next one changes only what differs from it.
    shown: RefCell<Chain>,
    /// Whether each node with children was open, kept while its item is recreated and after the
    /// node leaves the chain, so that undo brings it back as it was. A node never seen with
    /// children opens: what a command creates is shown.
    expanded: RefCell<HashMap<NodeId, bool>>,
    syncing: Cell<bool>,
}

impl ChainTree {
    pub fn new(parent: &Panel) -> ChainTree {
        let tree = TreeCtrl::builder(parent)
            .with_style(
                TreeCtrlStyle::HasButtons
                    | TreeCtrlStyle::LinesAtRoot
                    | TreeCtrlStyle::HideRoot
                    | TreeCtrlStyle::Single,
            )
            .build();
        // The native control wants its check boxes before its first item.
        platform::enable_tree_check_boxes(tree.get_handle());
        let root = tree
            .add_root("", None, None)
            .expect("the tree's hidden root");
        ChainTree {
            tree,
            root,
            items: RefCell::new(HashMap::new()),
            shown: RefCell::new(Chain::empty()),
            expanded: RefCell::new(HashMap::new()),
            syncing: Cell::new(false),
        }
    }

    /// Whether the tree is being brought up to date: its own events are not the user's then.
    pub fn syncing(&self) -> bool {
        self.syncing.get()
    }

    /// The node `item` stands for; `None` for the hidden root, which carries none.
    pub fn node_of(&self, item: &TreeItemId) -> Option<NodeId> {
        self.tree
            .get_custom_data_direct(item)
            .and_then(|data| data.downcast_ref::<NodeId>().copied())
    }

    /// The node of the selected item.
    pub fn selected(&self) -> Option<NodeId> {
        self.tree
            .get_selection()
            .and_then(|item| self.node_of(&item))
    }

    /// Brings the tree to `chain`, with `selection` selected, changing only what differs from
    /// what it shows.
    pub fn sync(&self, chain: &Chain, selection: Option<NodeId>) {
        self.syncing.set(true);
        {
            let items = self.items.borrow();
            let mut expanded = self.expanded.borrow_mut();
            for (id, item) in items.iter() {
                if self.tree.item_has_children(item) {
                    expanded.insert(*id, self.tree.is_expanded(item));
                }
            }
        }
        // The new selection first, when its item stays: deleting the selected item would
        // otherwise move the native selection, and the screen reader with it, somewhere else.
        let staying = |id: NodeId| {
            self.shown.borrow().locate(id).map(|l| l.parent) == chain.locate(id).map(|l| l.parent)
        };
        if let Some(id) = selection.filter(|id| staying(*id)) {
            self.select(id);
        }
        self.remove_moved_and_deleted(chain);
        // A selected node that moves among its siblings gets a new item. Otherwise a move down
        // recreates the sibling it passed and keeps the selected item: the native selection does
        // not change, and the screen reader says nothing of the move.
        if let Some(id) = selection.filter(|id| staying(*id))
            && self.shown.borrow().locate(id).map(|l| l.index) != chain.locate(id).map(|l| l.index)
            && let Some(node) = self.shown.borrow().node(id)
        {
            self.forget(node, true);
        }
        self.reconcile(&self.root.clone(), chain.roots());
        let checks: Vec<bool> = chain.nodes().iter().map(|n| !n.bypassed).collect();
        let found = platform::set_tree_checks(self.tree.get_handle(), &checks);
        if found != checks.len() {
            app_log::write(
                LogKind::Error,
                &format!("tree: {found} items for {} nodes", checks.len()),
            );
        }
        match selection {
            Some(id) => self.select(id),
            None => self.tree.unselect_all(),
        }
        *self.shown.borrow_mut() = chain.clone();
        self.syncing.set(false);
    }

    fn select(&self, id: NodeId) {
        if self.selected() == Some(id) {
            return;
        }
        if let Some(item) = self.items.borrow().get(&id) {
            self.tree.select_item(item);
            self.tree.ensure_visible(item);
        }
    }

    /// Deletes the items of the nodes gone from `chain` or moved under another parent, with
    /// their subtrees: a native item cannot change parent.
    fn remove_moved_and_deleted(&self, chain: &Chain) {
        let shown = self.shown.borrow();
        let gone =
            |id: NodeId| chain.locate(id).map(|l| l.parent) != shown.locate(id).map(|l| l.parent);
        for node in shown.nodes() {
            let parent_gone = shown
                .locate(node.id)
                .and_then(|l| l.parent)
                .is_some_and(|parent| gone(parent) || !self.items.borrow().contains_key(&parent));
            if gone(node.id) || parent_gone {
                self.forget(node, !parent_gone);
            }
        }
    }

    /// Forgets the item of `node` and of its descendants; deletes it natively if `delete`.
    fn forget(&self, node: &Node, delete: bool) {
        if let Some(item) = self.items.borrow_mut().remove(&node.id)
            && delete
        {
            self.tree.delete(&item);
        }
        for child in &node.children {
            self.forget(child, false);
        }
    }

    /// Makes the children of `parent` the items of `nodes`, in order: items already in place are
    /// kept and renamed if needed, the others are inserted, out-of-order ones recreated.
    fn reconcile(&self, parent: &TreeItemId, nodes: &[Node]) {
        for (index, node) in nodes.iter().enumerate() {
            let at_index = self.child_at(parent, index);
            let existing = self.items.borrow().get(&node.id).cloned();
            let (item, created) = match existing {
                Some(item) if at_index.as_ref().and_then(|i| self.node_of(i)) == Some(node.id) => {
                    let renamed = self
                        .shown
                        .borrow()
                        .node(node.id)
                        .is_none_or(|old| old.name != node.name);
                    if renamed {
                        self.tree.set_item_text(&item, &node.name);
                    }
                    (item, false)
                }
                Some(item) => {
                    // Out of order among its siblings: recreated where it belongs.
                    self.tree.delete(&item);
                    self.forget(node, false);
                    (self.insert(parent, index, node), true)
                }
                None => (self.insert(parent, index, node), true),
            };
            self.reconcile(&item, &node.children);
            let open = self.expanded.borrow().get(&node.id).copied();
            if created && !node.children.is_empty() && open != Some(false) {
                self.tree.expand(&item);
            }
        }
    }

    fn child_at(&self, parent: &TreeItemId, index: usize) -> Option<TreeItemId> {
        let (mut item, _) = self.tree.get_first_child(parent)?;
        for _ in 0..index {
            item = self.tree.get_next_sibling(&item)?;
        }
        Some(item)
    }

    fn insert(&self, parent: &TreeItemId, index: usize, node: &Node) -> TreeItemId {
        let item = self
            .tree
            .insert_item_before(parent, index, &node.name, None, None)
            .expect("a new tree item");
        self.tree.set_custom_data_direct(&item, node.id);
        self.items.borrow_mut().insert(node.id, item.clone());
        item
    }
}
