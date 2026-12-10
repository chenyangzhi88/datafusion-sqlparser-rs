// Licensed to the Apache Software Foundation (ASF) under one
// or more contributor license agreements.  See the NOTICE file
// distributed with this work for additional information
// regarding copyright ownership.  The ASF licenses this file
// to you under the Apache License, Version 2.0 (the
// "License"); you may not use this file except in compliance
// with the License.  You may obtain a copy of the License at
//
//   http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing,
// software distributed under the License is distributed on an
// "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY
// KIND, either express or implied.  See the License for the
// specific language governing permissions and limitations
// under the License.

//! Recursive visitors for ast Nodes. See [`Visitor`] for more details.

use crate::ast::{
    AttachedToken, CreateTable, DataType, Expr, MySqlAlterTableComment, MySqlText, ObjectName,
    OptimizerHintStyle, Query, Select, Statement, TableFactor, ValueWithSpan, Values,
};
use core::ops::ControlFlow;

/// A type that can be visited by a [`Visitor`]. See [`Visitor`] for
/// recursively visiting parsed SQL statements.
///
/// # Note
///
/// This trait should be automatically derived for sqlparser AST nodes
/// using the [Visit](sqlparser_derive::Visit) proc macro.
/// Manual implementations can override `visit` or `visit_dyn`.
///
/// ```text
/// #[cfg_attr(feature = "visitor", derive(Visit, VisitMut))]
/// ```
pub trait Visit {
    /// Visit this node with the provided [`Visitor`].
    ///
    /// Implementations should call the appropriate visitor hooks to traverse
    /// child nodes and return a `ControlFlow` value to allow early exit.
    #[inline]
    fn visit<V: Visitor>(&self, visitor: &mut V) -> ControlFlow<V::Break> {
        let mut adapter = DynVisitorAdapter {
            visitor,
            break_value: None,
        };
        let completed = self.visit_dyn(&mut adapter);
        adapter.finish(completed)
    }

    /// Erased traversal entry point. Stop and return `false` when a hook
    /// or child returns `false`.
    #[doc(hidden)]
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        // Downstream implementations can still override the generic entry
        // point. Reify their compile-time flags using a fixed set of types.
        match (
            visitor.visits_allocations(),
            visitor.visits_clone_allocations(),
        ) {
            (false, false) => self.visit(&mut TypedVisitor::<false, false>(visitor)),
            (false, true) => self.visit(&mut TypedVisitor::<false, true>(visitor)),
            (true, false) => self.visit(&mut TypedVisitor::<true, false>(visitor)),
            (true, true) => self.visit(&mut TypedVisitor::<true, true>(visitor)),
        }
        .is_continue()
    }
}

/// A type that can be visited by a [`VisitorMut`]. See [`VisitorMut`] for
/// recursively visiting parsed SQL statements.
///
/// # Note
///
/// This trait should be automatically derived for sqlparser AST nodes
/// using the [VisitMut](sqlparser_derive::VisitMut) proc macro.
/// Manual implementations can override `visit` or `visit_dyn`.
///
/// ```text
/// #[cfg_attr(feature = "visitor", derive(Visit, VisitMut))]
/// ```
pub trait VisitMut {
    /// Mutably visit this node with the provided [`VisitorMut`].
    ///
    /// Implementations should call the appropriate mutable visitor hooks to
    /// traverse and allow in-place mutation of child nodes. Returning a
    /// `ControlFlow` value permits early termination of the traversal.
    #[inline]
    fn visit<V: VisitorMut>(&mut self, visitor: &mut V) -> ControlFlow<V::Break> {
        let mut adapter = DynVisitorMutAdapter {
            visitor,
            break_value: None,
        };
        let completed = self.visit_dyn(&mut adapter);
        adapter.finish(completed)
    }

    /// Erased traversal entry point. Stop and return `false` when a hook
    /// or child returns `false`.
    #[doc(hidden)]
    fn visit_dyn(&mut self, visitor: &mut dyn DynVisitorMut) -> bool {
        if visitor.visits_storage_metadata() {
            self.visit(&mut TypedVisitorMut::<true>(visitor))
        } else {
            self.visit(&mut TypedVisitorMut::<false>(visitor))
        }
        .is_continue()
    }
}

impl<T: Visit> Visit for Option<T> {
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        match self {
            Some(value) => value.visit_dyn(visitor),
            None => true,
        }
    }
}

impl<T: Visit> Visit for Vec<T> {
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        if visitor.visits_allocations() && !visit_vec_allocation(self, visitor) {
            return false;
        }
        self.iter().all(|value| value.visit_dyn(visitor))
    }
}

pub(crate) fn visit_vec_allocation<T>(value: &Vec<T>, visitor: &mut dyn DynVisitor) -> bool {
    let count = if visitor.visits_clone_allocations() {
        value.len()
    } else {
        value.capacity()
    };
    visitor.visit_allocation(count.checked_mul(core::mem::size_of::<T>()), false)
}

impl<T: Visit> Visit for Box<T> {
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        if visitor.visits_allocations()
            && !visitor.visit_allocation(Some(core::mem::size_of::<T>()), false)
        {
            return false;
        }
        T::visit_dyn(self, visitor)
    }
}

impl<T: VisitMut> VisitMut for Option<T> {
    fn visit_dyn(&mut self, visitor: &mut dyn DynVisitorMut) -> bool {
        match self {
            Some(value) => value.visit_dyn(visitor),
            None => true,
        }
    }
}

impl<T: VisitMut> VisitMut for Vec<T> {
    fn visit_dyn(&mut self, visitor: &mut dyn DynVisitorMut) -> bool {
        self.iter_mut().all(|value| value.visit_dyn(visitor))
    }
}

impl<T: VisitMut> VisitMut for Box<T> {
    fn visit_dyn(&mut self, visitor: &mut dyn DynVisitorMut) -> bool {
        T::visit_dyn(self, visitor)
    }
}

macro_rules! visit_noop {
    ($($t:ty),+ $(,)?) => {
        $(impl Visit for $t {
            fn visit_dyn(&self, _: &mut dyn DynVisitor) -> bool {
                true
            }
        })+
        $(impl VisitMut for $t {
            fn visit_dyn(&mut self, _: &mut dyn DynVisitorMut) -> bool {
                true
            }
        })+
    };
}

visit_noop!(u8, u16, u32, u64, usize, i8, i16, i32, i64, char, bool);

impl Visit for String {
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        !visitor.visits_allocations()
            || visitor.visit_allocation(
                Some(if visitor.visits_clone_allocations() {
                    self.len()
                } else {
                    self.capacity()
                }),
                false,
            )
    }
}

impl VisitMut for String {
    fn visit_dyn(&mut self, _: &mut dyn DynVisitorMut) -> bool {
        true
    }
}

/// Forward allocation callbacks from metadata outside the executable AST.
pub(crate) fn visit_allocation_storage<T: Visit>(
    value: &T,
    visitor: &mut dyn DynVisitor,
    shared: bool,
) -> bool {
    struct Storage<'a> {
        visitor: &'a mut dyn DynVisitor,
        shared: bool,
    }

    impl DynVisitor for Storage<'_> {
        fn visits_allocations(&self) -> bool {
            true
        }

        fn visits_clone_allocations(&self) -> bool {
            self.visitor.visits_clone_allocations()
        }

        fn visit_allocation(&mut self, bytes: Option<usize>, shared: bool) -> bool {
            self.visitor.visit_allocation(bytes, self.shared || shared)
        }
    }

    !visitor.visits_allocations() || value.visit_dyn(&mut Storage { visitor, shared })
}

// A tuple can contain real AST children (for example MySQL trigger ordering).
// Traverse both components in source order rather than skipping the pair.
impl<A: Visit, B: Visit> Visit for (A, B) {
    fn visit_dyn(&self, visitor: &mut dyn DynVisitor) -> bool {
        self.0.visit_dyn(visitor) && self.1.visit_dyn(visitor)
    }
}

impl<A: VisitMut, B: VisitMut> VisitMut for (A, B) {
    fn visit_dyn(&mut self, visitor: &mut dyn DynVisitorMut) -> bool {
        self.0.visit_dyn(visitor) && self.1.visit_dyn(visitor)
    }
}

#[cfg(feature = "bigdecimal")]
visit_noop!(bigdecimal::BigDecimal);

/// A visitor that can be used to walk an AST tree.
///
/// `pre_visit_` methods are invoked before visiting all children of the
/// node and `post_visit_` methods are invoked after visiting all
/// children of the node.
///
/// # See also
///
/// These methods provide a more concise way of visiting nodes of a certain type:
/// * [visit_relations]
/// * [visit_expressions]
/// * [visit_statements]
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{Visit, Visitor, ObjectName, Expr};
/// # use core::ops::ControlFlow;
/// // A structure that records statements and relations
/// #[derive(Default)]
/// struct V {
///    visited: Vec<String>,
/// }
///
/// // Visit relations and exprs before children are visited (depth first walk)
/// // Note you can also visit statements and visit exprs after children have been visited
/// impl Visitor for V {
///   type Break = ();
///
///   fn pre_visit_relation(&mut self, relation: &ObjectName) -> ControlFlow<Self::Break> {
///     self.visited.push(format!("PRE: RELATION: {}", relation));
///     ControlFlow::Continue(())
///   }
///
///   fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Self::Break> {
///     self.visited.push(format!("PRE: EXPR: {}", expr));
///     ControlFlow::Continue(())
///   }
/// }
///
/// let sql = "SELECT a FROM foo where x IN (SELECT y FROM bar)";
/// let statements = Parser::parse_sql(&GenericDialect{}, sql)
///    .unwrap();
///
/// // Drive the visitor through the AST
/// let mut visitor = V::default();
/// statements.visit(&mut visitor);
///
/// // The visitor has visited statements and expressions in pre-traversal order
/// let expected : Vec<_> = [
///   "PRE: EXPR: a",
///   "PRE: RELATION: foo",
///   "PRE: EXPR: x IN (SELECT y FROM bar)",
///   "PRE: EXPR: x",
///   "PRE: EXPR: y",
///   "PRE: RELATION: bar",
/// ]
///   .into_iter().map(|s| s.to_string()).collect();
///
/// assert_eq!(visitor.visited, expected);
/// ```
pub trait Visitor {
    /// Type returned when the recursion returns early.
    ///
    /// Important note: The `Break` type should be kept as small as possible to prevent
    /// stack overflow during recursion. If you need to return an error, consider
    /// boxing it with `Box` to minimize stack usage.
    type Break;

    /// Opt in to traversal of allocation storage.
    const VISIT_ALLOCATIONS: bool = false;

    /// Account new owned buffers created by Clone using initialized lengths,
    /// while existing immutable Arc payloads remain shared. Only allocation
    /// visitors select this; executable traversal remains unchanged.
    const VISIT_CLONE_ALLOCATIONS: bool = false;

    /// Actual resident storage reached by this traversal. `None` reports a
    /// checked capacity overflow, never an inferred allocation or authority.
    /// Shared storage is reported separately so deep-copy admission can borrow
    /// the original owner instead of charging another copy. The default hook
    /// does nothing and changes no semantic visitation or evaluation order.
    fn visit_allocation(
        &mut self,
        _bytes: Option<usize>,
        _shared: bool,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Whether to descend into the rows of this VALUES clause.
    fn should_visit_values_rows(&mut self, _values: &Values) -> bool {
        true
    }

    /// Whether to descend into this query after its pre-visit callback.
    fn should_visit_query_children(&mut self, _query: &Query) -> bool {
        true
    }

    /// Invoked for any queries that appear in the AST before visiting children
    fn pre_visit_query(&mut self, _query: &Query) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any queries that appear in the AST after visiting children
    fn post_visit_query(&mut self, _query: &Query) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any [Select] that appear in the AST before visiting children
    fn pre_visit_select(&mut self, _select: &Select) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any [Select] that appear in the AST after visiting children
    fn post_visit_select(&mut self, _select: &Select) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any relations (e.g. tables) that appear in the AST before visiting children
    fn pre_visit_relation(&mut self, _relation: &ObjectName) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any relations (e.g. tables) that appear in the AST after visiting children
    fn post_visit_relation(&mut self, _relation: &ObjectName) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any table factors that appear in the AST before visiting children
    fn pre_visit_table_factor(&mut self, _table_factor: &TableFactor) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any table factors that appear in the AST after visiting children
    fn post_visit_table_factor(&mut self, _table_factor: &TableFactor) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any expressions that appear in the AST before visiting children
    fn pre_visit_expr(&mut self, _expr: &Expr) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any expressions that appear in the AST
    fn post_visit_expr(&mut self, _expr: &Expr) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any statements that appear in the AST before visiting children
    fn pre_visit_statement(&mut self, _statement: &Statement) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any statements that appear in the AST after visiting children
    fn post_visit_statement(&mut self, _statement: &Statement) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any Value that appear in the AST before visiting children
    fn pre_visit_value(&mut self, _value: &ValueWithSpan) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any Value that appear in the AST after visiting children
    fn post_visit_value(&mut self, _value: &ValueWithSpan) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for OptimizerHintStyle traversal.
    fn pre_visit_optimizer_hint(&mut self, _hint: &OptimizerHintStyle) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for CreateTable traversal.
    fn pre_visit_create_table(&mut self, _table: &CreateTable) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for MySqlAlterTableComment traversal.
    fn pre_visit_mysql_table_comment(
        &mut self,
        _comment: &MySqlAlterTableComment,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for AttachedToken traversal.
    fn pre_visit_mysql_table_comment_token(
        &mut self,
        _token: &AttachedToken,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for AttachedToken traversal.
    fn post_visit_mysql_table_comment_token(
        &mut self,
        _token: &AttachedToken,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for MySqlAlterTableComment traversal.
    fn post_visit_mysql_table_comment(
        &mut self,
        _comment: &MySqlAlterTableComment,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Native text roles are visible without rendering/decoding their bytes.
    fn pre_visit_mysql_text(&mut self, _text: &MySqlText) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked after a native text node without decoding or rendering its bytes.
    /// The default continues traversal; returning `Break` stops the same walk.
    fn post_visit_mysql_text(&mut self, _text: &MySqlText) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Includes nested container/member types through the existing derive walk.
    fn pre_visit_data_type(&mut self, _data_type: &DataType) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked after a data type's derived child traversal, including nested
    /// container types and native byte members. The default is a no-op.
    fn post_visit_data_type(&mut self, _data_type: &DataType) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
}

/// Forward the callbacks used to receive storage outside the executable AST.
pub(crate) fn visit_storage_metadata_mut<T: VisitMut>(
    value: &mut T,
    visitor: &mut dyn DynVisitorMut,
) -> bool {
    struct Storage<'a>(&'a mut dyn DynVisitorMut);

    impl DynVisitorMut for Storage<'_> {
        fn visits_storage_metadata(&self) -> bool {
            true
        }

        fn pre_visit_expr(&mut self, value: &mut Expr) -> bool {
            self.0.pre_visit_expr(value)
        }

        fn pre_visit_mysql_text(&mut self, value: &mut MySqlText) -> bool {
            self.0.pre_visit_mysql_text(value)
        }

        fn post_visit_mysql_text(&mut self, value: &mut MySqlText) -> bool {
            self.0.post_visit_mysql_text(value)
        }

        fn visit_optimizer_hint_storage(&mut self, value: &mut OptimizerHintStyle) -> bool {
            self.0.visit_optimizer_hint_storage(value)
        }
    }

    !visitor.visits_storage_metadata() || value.visit_dyn(&mut Storage(visitor))
}

/// A visitor that can be used to mutate an AST tree.
///
/// `pre_visit_` methods are invoked before visiting all children of the
/// node and `post_visit_` methods are invoked after visiting all
/// children of the node.
///
/// # See also
///
/// These methods provide a more concise way of visiting nodes of a certain type:
/// * [visit_relations_mut]
/// * [visit_expressions_mut]
/// * [visit_statements_mut]
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{VisitMut, VisitorMut, ObjectName, Expr, Ident};
/// # use core::ops::ControlFlow;
///
/// // A visitor that replaces "to_replace" with "replaced" in all expressions
/// struct Replacer;
///
/// // Visit each expression after its children have been visited
/// impl VisitorMut for Replacer {
///   type Break = ();
///
///   fn post_visit_expr(&mut self, expr: &mut Expr) -> ControlFlow<Self::Break> {
///     if let Expr::Identifier(Ident{ value, ..}) = expr {
///         *value = value.replace("to_replace", "replaced")
///     }
///     ControlFlow::Continue(())
///   }
/// }
///
/// let sql = "SELECT to_replace FROM foo where to_replace IN (SELECT to_replace FROM bar)";
/// let mut statements = Parser::parse_sql(&GenericDialect{}, sql).unwrap();
///
/// // Drive the visitor through the AST
/// statements.visit(&mut Replacer);
///
/// assert_eq!(statements[0].to_string(), "SELECT replaced FROM foo WHERE replaced IN (SELECT replaced FROM bar)");
/// ```
pub trait VisitorMut {
    /// Type returned when the recursion returns early.
    ///
    /// Important note: The `Break` type should be kept as small as possible to prevent
    /// stack overflow during recursion. If you need to return an error, consider
    /// boxing it with `Box` to minimize stack usage.
    type Break;

    /// Only the selected receiving-storage pass inspects inert naming/hint
    /// metadata. Ordinary mutable semantic visitors preserve their frontier.
    const VISIT_STORAGE_METADATA: bool = false;

    /// Visit inert hint storage only for the receiving pass that explicitly
    /// enables [`Self::VISIT_STORAGE_METADATA`].
    fn visit_optimizer_hint_storage(
        &mut self,
        _hint: &mut crate::ast::OptimizerHintStyle,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any queries that appear in the AST before visiting children
    fn pre_visit_query(&mut self, _query: &mut Query) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any queries that appear in the AST after visiting children
    fn post_visit_query(&mut self, _query: &mut Query) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any [Select] that appear in the AST before visiting children
    fn pre_visit_select(&mut self, _select: &mut Select) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any [Select] that appear in the AST after visiting children
    fn post_visit_select(&mut self, _select: &mut Select) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any relations (e.g. tables) that appear in the AST before visiting children
    fn pre_visit_relation(&mut self, _relation: &mut ObjectName) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any relations (e.g. tables) that appear in the AST after visiting children
    fn post_visit_relation(&mut self, _relation: &mut ObjectName) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any table factors that appear in the AST before visiting children
    fn pre_visit_table_factor(
        &mut self,
        _table_factor: &mut TableFactor,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any table factors that appear in the AST after visiting children
    fn post_visit_table_factor(
        &mut self,
        _table_factor: &mut TableFactor,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any expressions that appear in the AST before visiting children
    fn pre_visit_expr(&mut self, _expr: &mut Expr) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any expressions that appear in the AST
    fn post_visit_expr(&mut self, _expr: &mut Expr) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any statements that appear in the AST before visiting children
    fn pre_visit_statement(&mut self, _statement: &mut Statement) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any statements that appear in the AST after visiting children
    fn post_visit_statement(&mut self, _statement: &mut Statement) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any value that appear in the AST before visiting children
    fn pre_visit_value(&mut self, _value: &mut ValueWithSpan) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }

    /// Invoked for any statements that appear in the AST after visiting children
    fn post_visit_value(&mut self, _value: &mut ValueWithSpan) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for OptimizerHintStyle traversal.
    fn pre_visit_optimizer_hint(
        &mut self,
        _hint: &mut OptimizerHintStyle,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for CreateTable traversal.
    fn pre_visit_create_table(&mut self, _table: &mut CreateTable) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for MySqlAlterTableComment traversal.
    fn pre_visit_mysql_table_comment(
        &mut self,
        _comment: &mut MySqlAlterTableComment,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for AttachedToken traversal.
    fn pre_visit_mysql_table_comment_token(
        &mut self,
        _token: &mut AttachedToken,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for AttachedToken traversal.
    fn post_visit_mysql_table_comment_token(
        &mut self,
        _token: &mut AttachedToken,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Hook for MySqlAlterTableComment traversal.
    fn post_visit_mysql_table_comment(
        &mut self,
        _comment: &mut MySqlAlterTableComment,
    ) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked before a mutable native text node. Mutation does not bypass its
    /// checked source/admission APIs or convert source bytes into compiler proof.
    fn pre_visit_mysql_text(&mut self, _text: &mut MySqlText) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked after a mutable native text node; the default continues the walk
    /// without decoding, rendering or reattaching its source.
    fn post_visit_mysql_text(&mut self, _text: &mut MySqlText) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked before a mutable data type's children, including native ENUM/SET
    /// members. Returning `Break` stops the existing traversal.
    fn pre_visit_data_type(&mut self, _data_type: &mut DataType) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
    /// Invoked after a mutable data type and its derived children; the default
    /// does not alter the generic or native type representation.
    fn post_visit_data_type(&mut self, _data_type: &mut DataType) -> ControlFlow<Self::Break> {
        ControlFlow::Continue(())
    }
}

// Keep the hook signatures in one place for erasure and the reverse bridge.
// The typed adapter owns the break payload; only the continue/break bit
// crosses the erased traversal.
macro_rules! define_dyn_visitor {
    (
        $dyn_trait:ident, $adapter:ident, $bridge:ident, $typed_trait:ident;
        $( $flag:ident => $flag_method:ident ),+;
        $( select $selector:ident($node:ident: $node_type:ty); )*
        $( fn $hook:ident($( $arg:ident: $arg_type:ty ),+); )+
    ) => {
        #[doc(hidden)]
        pub trait $dyn_trait {
            $(
                fn $flag_method(&self) -> bool {
                    false
                }
            )+

            $(
                fn $selector(&mut self, $node: $node_type) -> bool {
                    let _ = $node;
                    true
                }
            )*
            $(
                fn $hook(&mut self, $( $arg: $arg_type ),+) -> bool {
                    $( let _ = $arg; )+
                    true
                }
            )+
        }

        struct $adapter<'a, V: $typed_trait> {
            visitor: &'a mut V,
            break_value: Option<V::Break>,
        }

        impl<V: $typed_trait> $adapter<'_, V> {
            fn finish(self, completed: bool) -> ControlFlow<V::Break> {
                if completed {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(self.break_value.expect("erased visitor stopped without a break value"))
                }
            }
        }

        impl<V: $typed_trait> $dyn_trait for $adapter<'_, V> {
            $(
                fn $flag_method(&self) -> bool {
                    V::$flag
                }
            )+

            $(
                fn $selector(&mut self, $node: $node_type) -> bool {
                    self.visitor.$selector($node)
                }
            )*
            $(
                fn $hook(&mut self, $( $arg: $arg_type ),+) -> bool {
                    match self.visitor.$hook($( $arg ),+) {
                        ControlFlow::Continue(()) => true,
                        ControlFlow::Break(value) => {
                            self.break_value = Some(value);
                            false
                        }
                    }
                }
            )+
        }

        struct $bridge<'a, $( const $flag: bool ),+>(&'a mut dyn $dyn_trait);

        impl<$( const $flag: bool ),+> $typed_trait for $bridge<'_, $( $flag ),+> {
            type Break = ();
            $( const $flag: bool = $flag; )+

            $(
                fn $selector(&mut self, $node: $node_type) -> bool {
                    self.0.$selector($node)
                }
            )*
            $(
                fn $hook(&mut self, $( $arg: $arg_type ),+) -> ControlFlow<()> {
                    if self.0.$hook($( $arg ),+) {
                        ControlFlow::Continue(())
                    } else {
                        ControlFlow::Break(())
                    }
                }
            )+
        }
    };
}

define_dyn_visitor! {
    DynVisitor, DynVisitorAdapter, TypedVisitor, Visitor;
    VISIT_ALLOCATIONS => visits_allocations,
    VISIT_CLONE_ALLOCATIONS => visits_clone_allocations;
    select should_visit_values_rows(values: &Values);
    select should_visit_query_children(query: &Query);
    fn visit_allocation(bytes: Option<usize>, shared: bool);
    fn pre_visit_query(query: &Query);
    fn post_visit_query(query: &Query);
    fn pre_visit_select(select: &Select);
    fn post_visit_select(select: &Select);
    fn pre_visit_relation(relation: &ObjectName);
    fn post_visit_relation(relation: &ObjectName);
    fn pre_visit_table_factor(table_factor: &TableFactor);
    fn post_visit_table_factor(table_factor: &TableFactor);
    fn pre_visit_expr(expr: &Expr);
    fn post_visit_expr(expr: &Expr);
    fn pre_visit_statement(statement: &Statement);
    fn post_visit_statement(statement: &Statement);
    fn pre_visit_value(value: &ValueWithSpan);
    fn post_visit_value(value: &ValueWithSpan);
    fn pre_visit_optimizer_hint(hint: &OptimizerHintStyle);
    fn pre_visit_create_table(table: &CreateTable);
    fn pre_visit_mysql_table_comment(comment: &MySqlAlterTableComment);
    fn pre_visit_mysql_table_comment_token(token: &AttachedToken);
    fn post_visit_mysql_table_comment_token(token: &AttachedToken);
    fn post_visit_mysql_table_comment(comment: &MySqlAlterTableComment);
    fn pre_visit_mysql_text(text: &MySqlText);
    fn post_visit_mysql_text(text: &MySqlText);
    fn pre_visit_data_type(data_type: &DataType);
    fn post_visit_data_type(data_type: &DataType);
}

define_dyn_visitor! {
    DynVisitorMut, DynVisitorMutAdapter, TypedVisitorMut, VisitorMut;
    VISIT_STORAGE_METADATA => visits_storage_metadata;
    fn visit_optimizer_hint_storage(hint: &mut OptimizerHintStyle);
    fn pre_visit_query(query: &mut Query);
    fn post_visit_query(query: &mut Query);
    fn pre_visit_select(select: &mut Select);
    fn post_visit_select(select: &mut Select);
    fn pre_visit_relation(relation: &mut ObjectName);
    fn post_visit_relation(relation: &mut ObjectName);
    fn pre_visit_table_factor(table_factor: &mut TableFactor);
    fn post_visit_table_factor(table_factor: &mut TableFactor);
    fn pre_visit_expr(expr: &mut Expr);
    fn post_visit_expr(expr: &mut Expr);
    fn pre_visit_statement(statement: &mut Statement);
    fn post_visit_statement(statement: &mut Statement);
    fn pre_visit_value(value: &mut ValueWithSpan);
    fn post_visit_value(value: &mut ValueWithSpan);
    fn pre_visit_optimizer_hint(hint: &mut OptimizerHintStyle);
    fn pre_visit_create_table(table: &mut CreateTable);
    fn pre_visit_mysql_table_comment(comment: &mut MySqlAlterTableComment);
    fn pre_visit_mysql_table_comment_token(token: &mut AttachedToken);
    fn post_visit_mysql_table_comment_token(token: &mut AttachedToken);
    fn post_visit_mysql_table_comment(comment: &mut MySqlAlterTableComment);
    fn pre_visit_mysql_text(text: &mut MySqlText);
    fn post_visit_mysql_text(text: &mut MySqlText);
    fn pre_visit_data_type(data_type: &mut DataType);
    fn post_visit_data_type(data_type: &mut DataType);
}

struct RelationVisitor<F>(F);

impl<E, F: FnMut(&ObjectName) -> ControlFlow<E>> Visitor for RelationVisitor<F> {
    type Break = E;

    fn pre_visit_relation(&mut self, relation: &ObjectName) -> ControlFlow<Self::Break> {
        self.0(relation)
    }
}

impl<E, F: FnMut(&mut ObjectName) -> ControlFlow<E>> VisitorMut for RelationVisitor<F> {
    type Break = E;

    fn post_visit_relation(&mut self, relation: &mut ObjectName) -> ControlFlow<Self::Break> {
        self.0(relation)
    }
}

/// Invokes the provided closure on all relations (e.g. table names) present in `v`
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{visit_relations};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT a FROM foo where x IN (SELECT y FROM bar)";
/// let statements = Parser::parse_sql(&GenericDialect{}, sql)
///    .unwrap();
///
/// // visit statements, capturing relations (table names)
/// let mut visited = vec![];
/// visit_relations(&statements, |relation| {
///   visited.push(format!("RELATION: {}", relation));
///   ControlFlow::<()>::Continue(())
/// });
///
/// let expected : Vec<_> = [
///   "RELATION: foo",
///   "RELATION: bar",
/// ]
///   .into_iter().map(|s| s.to_string()).collect();
///
/// assert_eq!(visited, expected);
/// ```
pub fn visit_relations<V, E, F>(v: &V, f: F) -> ControlFlow<E>
where
    V: Visit,
    F: FnMut(&ObjectName) -> ControlFlow<E>,
{
    let mut visitor = RelationVisitor(f);
    v.visit(&mut visitor)?;
    ControlFlow::Continue(())
}

/// Invokes the provided closure with a mutable reference to all relations (e.g. table names)
/// present in `v`.
///
/// When the closure mutates its argument, the new mutated relation will not be visited again.
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{ObjectName, ObjectNamePart, Ident, visit_relations_mut};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT a FROM foo";
/// let mut statements = Parser::parse_sql(&GenericDialect{}, sql)
///    .unwrap();
///
/// // visit statements, renaming table foo to bar
/// visit_relations_mut(&mut statements, |table| {
///   table.0[0] = ObjectNamePart::Identifier(Ident::new("bar"));
///   ControlFlow::<()>::Continue(())
/// });
///
/// assert_eq!(statements[0].to_string(), "SELECT a FROM bar");
/// ```
pub fn visit_relations_mut<V, E, F>(v: &mut V, f: F) -> ControlFlow<E>
where
    V: VisitMut,
    F: FnMut(&mut ObjectName) -> ControlFlow<E>,
{
    let mut visitor = RelationVisitor(f);
    v.visit(&mut visitor)?;
    ControlFlow::Continue(())
}

struct ExprVisitor<F>(F);

impl<E, F: FnMut(&Expr) -> ControlFlow<E>> Visitor for ExprVisitor<F> {
    type Break = E;

    fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Self::Break> {
        self.0(expr)
    }
}

impl<E, F: FnMut(&mut Expr) -> ControlFlow<E>> VisitorMut for ExprVisitor<F> {
    type Break = E;

    fn post_visit_expr(&mut self, expr: &mut Expr) -> ControlFlow<Self::Break> {
        self.0(expr)
    }
}

/// Invokes the provided closure on all expressions (e.g. `1 + 2`) present in `v`
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{visit_expressions};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT a FROM foo where x IN (SELECT y FROM bar)";
/// let statements = Parser::parse_sql(&GenericDialect{}, sql)
///    .unwrap();
///
/// // visit all expressions
/// let mut visited = vec![];
/// visit_expressions(&statements, |expr| {
///   visited.push(format!("EXPR: {}", expr));
///   ControlFlow::<()>::Continue(())
/// });
///
/// let expected : Vec<_> = [
///   "EXPR: a",
///   "EXPR: x IN (SELECT y FROM bar)",
///   "EXPR: x",
///   "EXPR: y",
/// ]
///   .into_iter().map(|s| s.to_string()).collect();
///
/// assert_eq!(visited, expected);
/// ```
pub fn visit_expressions<V, E, F>(v: &V, f: F) -> ControlFlow<E>
where
    V: Visit,
    F: FnMut(&Expr) -> ControlFlow<E>,
{
    let mut visitor = ExprVisitor(f);
    v.visit(&mut visitor)?;
    ControlFlow::Continue(())
}

/// Invokes the provided closure iteratively with a mutable reference to all expressions
/// present in `v`.
///
/// This performs a depth-first search, so if the closure mutates the expression
///
/// # Example
///
/// ## Remove all select limits in sub-queries
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{Expr, visit_expressions_mut, visit_statements_mut};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT (SELECT y FROM z LIMIT 9) FROM t LIMIT 3";
/// let mut statements = Parser::parse_sql(&GenericDialect{}, sql).unwrap();
///
/// // Remove all select limits in sub-queries
/// visit_expressions_mut(&mut statements, |expr| {
///   if let Expr::Subquery(q) = expr {
///      q.limit_clause = None;
///   }
///   ControlFlow::<()>::Continue(())
/// });
///
/// assert_eq!(statements[0].to_string(), "SELECT (SELECT y FROM z) FROM t LIMIT 3");
/// ```
///
/// ## Wrap column name in function call
///
/// This demonstrates how to effectively replace an expression with another more complicated one
/// that references the original. This example avoids unnecessary allocations by using the
/// [`std::mem`] family of functions.
///
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::*;
/// # use core::ops::ControlFlow;
/// let sql = "SELECT x, y FROM t";
/// let mut statements = Parser::parse_sql(&GenericDialect{}, sql).unwrap();
///
/// visit_expressions_mut(&mut statements, |expr| {
///   if matches!(expr, Expr::Identifier(col_name) if col_name.value == "x") {
///     let old_expr = std::mem::replace(expr, Expr::value(Value::Null));
///     *expr = Expr::Function(Function {
///           name: ObjectName::from(vec![Ident::new("f")]),
///           uses_odbc_syntax: false,
///           mysql_literal_source: None,
///           origin: sqlparser::ast::FunctionOrigin::Compiler,
///           args: FunctionArguments::List(FunctionArgumentList {
///               duplicate_treatment: None,
///               args: vec![FunctionArg::Unnamed(FunctionArgExpr::Expr(old_expr))],
///               clauses: vec![],
///           }),
///           null_treatment: None,
///           from_first_last: None,
///           filter: None,
///           over: None,
///           parameters: FunctionArguments::None,
///           within_group: vec![],
///      });
///   }
///   ControlFlow::<()>::Continue(())
/// });
///
/// assert_eq!(statements[0].to_string(), "SELECT f(x), y FROM t");
/// ```
pub fn visit_expressions_mut<V, E, F>(v: &mut V, f: F) -> ControlFlow<E>
where
    V: VisitMut,
    F: FnMut(&mut Expr) -> ControlFlow<E>,
{
    v.visit(&mut ExprVisitor(f))?;
    ControlFlow::Continue(())
}

struct StatementVisitor<F>(F);

impl<E, F: FnMut(&Statement) -> ControlFlow<E>> Visitor for StatementVisitor<F> {
    type Break = E;

    fn pre_visit_statement(&mut self, statement: &Statement) -> ControlFlow<Self::Break> {
        self.0(statement)
    }
}

impl<E, F: FnMut(&mut Statement) -> ControlFlow<E>> VisitorMut for StatementVisitor<F> {
    type Break = E;

    fn post_visit_statement(&mut self, statement: &mut Statement) -> ControlFlow<Self::Break> {
        self.0(statement)
    }
}

/// Invokes the provided closure iteratively with a mutable reference to all statements
/// present in `v` (e.g. `SELECT`, `CREATE TABLE`, etc).
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{visit_statements};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT a FROM foo where x IN (SELECT y FROM bar); CREATE TABLE baz(q int)";
/// let statements = Parser::parse_sql(&GenericDialect{}, sql)
///    .unwrap();
///
/// // visit all statements
/// let mut visited = vec![];
/// visit_statements(&statements, |stmt| {
///   visited.push(format!("STATEMENT: {}", stmt));
///   ControlFlow::<()>::Continue(())
/// });
///
/// let expected : Vec<_> = [
///   "STATEMENT: SELECT a FROM foo WHERE x IN (SELECT y FROM bar)",
///   "STATEMENT: CREATE TABLE baz (q INT)"
/// ]
///   .into_iter().map(|s| s.to_string()).collect();
///
/// assert_eq!(visited, expected);
/// ```
pub fn visit_statements<V, E, F>(v: &V, f: F) -> ControlFlow<E>
where
    V: Visit,
    F: FnMut(&Statement) -> ControlFlow<E>,
{
    let mut visitor = StatementVisitor(f);
    v.visit(&mut visitor)?;
    ControlFlow::Continue(())
}

/// Invokes the provided closure on all statements (e.g. `SELECT`, `CREATE TABLE`, etc) present in `v`
///
/// # Example
/// ```
/// # use sqlparser::parser::Parser;
/// # use sqlparser::dialect::GenericDialect;
/// # use sqlparser::ast::{Statement, visit_statements_mut};
/// # use core::ops::ControlFlow;
/// let sql = "SELECT x FROM foo LIMIT 9+$limit; SELECT * FROM t LIMIT f()";
/// let mut statements = Parser::parse_sql(&GenericDialect{}, sql).unwrap();
///
/// // Remove all select limits in outer statements (not in sub-queries)
/// visit_statements_mut(&mut statements, |stmt| {
///   if let Statement::Query(q) = stmt {
///      q.limit_clause = None;
///   }
///   ControlFlow::<()>::Continue(())
/// });
///
/// assert_eq!(statements[0].to_string(), "SELECT x FROM foo");
/// assert_eq!(statements[1].to_string(), "SELECT * FROM t");
/// ```
pub fn visit_statements_mut<V, E, F>(v: &mut V, f: F) -> ControlFlow<E>
where
    V: VisitMut,
    F: FnMut(&mut Statement) -> ControlFlow<E>,
{
    v.visit(&mut StatementVisitor(f))?;
    ControlFlow::Continue(())
}
