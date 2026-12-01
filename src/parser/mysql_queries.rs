// Licensed to the Apache Software Foundation (ASF) under one
// or more contributor license agreements. See the NOTICE file
// distributed with this work for additional information
// regarding copyright ownership. The ASF licenses this file
// to you under the Apache License, Version 2.0 (the
// "License"); you may not use this file except in compliance
// with the License. You may obtain a copy of the License at
//
//   http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing,
// software distributed under the License is distributed on an
// "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY
// KIND, either express or implied. See the License for the
// specific language governing permissions and limitations
// under the License.

//! Query-shaped MySQL statements and query bodies.

use super::*;

impl Parser<'_> {
    pub(super) fn parse_mysql_do(
        &mut self,
        token: TokenWithSpan,
    ) -> Result<Statement, ParserError> {
        let projection = self.parse_comma_separated(|parser| {
            let start = parser.index;
            let expr = parser.parse_expr()?;
            if parser.tokens.raw().is_some() {
                let (source_occurrence, cpp_piece_range) =
                    parser.mysql_source_range(start, parser.index)?;
                Ok(SelectItem::MySqlProjection {
                    expr,
                    alias: None,
                    source_occurrence,
                    cpp_piece_range,
                    bound_cpp: None,
                    source_literal: None,
                })
            } else {
                Ok(SelectItem::UnnamedExpr(expr))
            }
        })?;
        let mut select = select(projection, Vec::new(), None);
        select.select_token = token.into();
        Ok(Statement::Query(Box::new(query(select, Vec::new()))))
    }

    pub(super) fn parse_mysql_table_query(&mut self) -> Result<SetExpr, ParserError> {
        let token = self.expect_keyword(Keyword::TABLE)?;
        let mut parts = vec![self.parse_identifier()?];
        if self.consume_token(&Token::Period) {
            parts.push(self.parse_identifier()?);
        }
        let mut select = select(wildcard(), vec![table(ObjectName::from(parts))], None);
        select.select_token = token.into();
        Ok(SetExpr::Select(Box::new(select)))
    }

    pub(super) fn parse_mysql_show_metadata(&mut self) -> Result<Option<Statement>, ParserError> {
        if self.peek_mysql_words(&["PRIVILEGES"]) || self.peek_mysql_words(&["PLUGINS"]) {
            // These commands already have dedicated runtime metadata paths.
            return Ok(Some(Statement::ShowVariable {
                variable: vec![self.parse_identifier()?],
            }));
        }
        let routine = if self.parse_keywords(&[Keyword::FUNCTION, Keyword::STATUS]) {
            "FUNCTION"
        } else if self.parse_keywords(&[Keyword::PROCEDURE, Keyword::STATUS]) {
            "PROCEDURE"
        } else {
            return Ok(None);
        };
        let filter = if self.parse_keyword(Keyword::LIKE) {
            let pattern = if self.tokens.raw().is_some() {
                Expr::Value(self.parse_mysql_load_text(MySqlTextRole::Literal, false)?)
            } else {
                Expr::Value(Value::SingleQuotedString(self.parse_literal_string()?).into())
            };
            Some(ShowStatementFilter::MySqlLike(pattern))
        } else if self.parse_keyword(Keyword::WHERE) {
            Some(ShowStatementFilter::Where(self.parse_expr()?))
        } else {
            None
        };
        Ok(Some(Statement::Query(Box::new(routine_status(
            routine, filter,
        )))))
    }
}

fn routine_status(routine: &str, filter: Option<ShowStatementFilter>) -> Query {
    let projection = [
        ("routine_schema", "Db"),
        ("routine_name", "Name"),
        ("routine_type", "Type"),
        ("definer", "Definer"),
        ("last_altered", "Modified"),
        ("created", "Created"),
        ("security_type", "Security_type"),
        ("routine_comment", "Comment"),
        ("character_set_client", "character_set_client"),
        ("collation_connection", "collation_connection"),
        ("database_collation", "Database Collation"),
    ]
    .into_iter()
    .map(|(column, alias)| SelectItem::ExprWithAlias {
        expr: Expr::Identifier(Ident::new(column)),
        alias: Ident::with_quote('`', alias),
    })
    .collect();
    let from = vec![table(ObjectName::from(vec![
        Ident::new("information_schema"),
        Ident::new("routines"),
    ]))];
    let mut selection = Expr::BinaryOp {
        left: Box::new(Expr::Identifier(Ident::new("routine_type"))),
        op: BinaryOperator::Eq,
        right: Box::new(Expr::Value(
            Value::SingleQuotedString(routine.into()).into(),
        )),
    };
    let mut predicate = None;
    match filter {
        Some(ShowStatementFilter::MySqlLike(pattern)) => {
            selection = Expr::BinaryOp {
                left: Box::new(selection),
                op: BinaryOperator::And,
                right: Box::new(Expr::Like {
                    negated: false,
                    quantifier: None,
                    expr: Box::new(Expr::Identifier(Ident::new("routine_name"))),
                    pattern: Box::new(pattern),
                    escape_char: None,
                }),
            };
        }
        Some(ShowStatementFilter::Where(expression)) => predicate = Some(expression),
        _ => {}
    }
    let inner = select(projection, from, Some(selection));
    let output = if let Some(predicate) = predicate {
        let relation = TableFactor::Derived {
            origin: DerivedTableOrigin::Source,
            lateral: false,
            subquery: Box::new(query(inner, Vec::new())),
            alias: Some(TableAlias {
                explicit: true,
                name: Ident::new("show_rows"),
                columns: Vec::new(),
                at: None,
            }),
            sample: None,
        };
        select(
            wildcard(),
            vec![TableWithJoins {
                relation,
                joins: Vec::new(),
            }],
            Some(predicate),
        )
    } else {
        inner
    };
    query(
        output,
        ["Db", "Name"]
            .into_iter()
            .map(|name| OrderByExpr::from(Ident::with_quote('`', name)))
            .collect(),
    )
}

pub(super) fn table(name: ObjectName) -> TableWithJoins {
    TableWithJoins {
        relation: TableFactor::Table {
            name,
            alias: None,
            args: None,
            with_hints: Vec::new(),
            version: None,
            with_ordinality: false,
            partitions: Vec::new(),
            json_path: None,
            sample: None,
            index_hints: Vec::new(),
        },
        joins: Vec::new(),
    }
}

fn wildcard() -> Vec<SelectItem> {
    vec![SelectItem::Wildcard(WildcardAdditionalOptions::default())]
}

fn select(
    projection: Vec<SelectItem>,
    from: Vec<TableWithJoins>,
    selection: Option<Expr>,
) -> Select {
    Select {
        select_token: AttachedToken::empty(),
        optimizer_hints: Vec::new(),
        distinct: None,
        select_modifiers: None,
        top: None,
        top_before_distinct: false,
        projection,
        exclude: None,
        into: None,
        from,
        lateral_views: Vec::new(),
        prewhere: None,
        selection,
        connect_by: Vec::new(),
        group_by: GroupByExpr::Expressions(Vec::new(), Vec::new()),
        cluster_by: Vec::new(),
        distribute_by: Vec::new(),
        sort_by: Vec::new(),
        having: None,
        named_window: Vec::new(),
        qualify: None,
        window_before_qualify: false,
        value_table_mode: None,
        flavor: SelectFlavor::Standard,
    }
}

fn query(select: Select, order_by: Vec<OrderByExpr>) -> Query {
    Query {
        with: None,
        body: Box::new(SetExpr::Select(Box::new(select))),
        order_by: (!order_by.is_empty()).then_some(OrderBy {
            kind: OrderByKind::Expressions(order_by),
            interpolate: None,
        }),
        limit_clause: None,
        fetch: None,
        locks: Vec::new(),
        for_clause: None,
        settings: None,
        format_clause: None,
        pipe_operators: Vec::new(),
    }
}
