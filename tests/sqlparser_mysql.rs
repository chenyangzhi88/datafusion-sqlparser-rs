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

#![warn(clippy::all)]
//! Test SQL syntax specific to MySQL. The parser based on the generic dialect
//! is also tested (on the inputs it can handle).

use helpers::attached_token::AttachedToken;
use matches::assert_matches;

use sqlparser::ast::MysqlInsertPriority::{Delayed, HighPriority, LowPriority};
use sqlparser::ast::*;
use sqlparser::dialect::{GenericDialect, MySqlDialect};
use sqlparser::parser::{Parser, ParserError, ParserOptions};
use sqlparser::tokenizer::Span;
use sqlparser::tokenizer::Token;
use sqlparser::tokenizer::{
    MySqlLexicalUnit, MySqlSourceAdapter, MySqlSourceError, MySqlSourceErrorKind,
};
use std::sync::Arc;
use test_utils::*;

#[macro_use]
mod test_utils;

#[test]
fn mysql_option_dialect_keeps_the_actual_explain_connection_grammar() {
    for ansi_quotes in [false, true] {
        for no_backslash_escapes in [false, true] {
            for pipes_as_concat in [false, true] {
                let dialect =
                    MySqlDialect::with_options(ansi_quotes, pipes_as_concat, no_backslash_escapes);
                for sql in [
                    "EXPLAIN FOR CONNECTION 1",
                    "EXPLAIN FORMAT=JSON FOR CONNECTION 0xFFFFFFFF",
                ] {
                    let statements = sqlparser::parser::Parser::parse_sql(&dialect, sql).unwrap();
                    assert!(
                        matches!(&statements[0], Statement::ExplainForConnection { .. }),
                        "{sql}"
                    );
                }
                assert!(sqlparser::parser::Parser::parse_sql(
                    &dialect,
                    "EXPLAIN FOR CONNECTION @id"
                )
                .is_err());
            }
        }
    }
}

fn mysql() -> TestedDialects {
    TestedDialects::new(vec![Box::new(MySqlDialect {})])
}

fn mysql_and_generic() -> TestedDialects {
    TestedDialects::new(vec![Box::new(MySqlDialect {}), Box::new(GenericDialect {})])
}

#[test]
fn parse_identifiers() {
    mysql().verified_stmt("SELECT $a$, àà");
}

#[test]
fn parse_literal_string() {
    let sql = r#"SELECT 'single', "double""#;
    let select = mysql().verified_only_select(sql);
    assert_eq!(2, select.projection.len());
    assert_eq!(
        &Expr::Value((Value::SingleQuotedString("single".to_string())).with_empty_span()),
        expr_from_projection(&select.projection[0])
    );
    assert_eq!(
        &Expr::Value((Value::DoubleQuotedString("double".to_string())).with_empty_span()),
        expr_from_projection(&select.projection[1])
    );
}

#[test]
fn parse_flush() {
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH OPTIMIZER_COSTS"),
        Statement::Flush {
            location: None,
            object_type: FlushType::OptimizerCosts,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH BINARY LOGS"),
        Statement::Flush {
            location: None,
            object_type: FlushType::BinaryLogs,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH ENGINE LOGS"),
        Statement::Flush {
            location: None,
            object_type: FlushType::EngineLogs,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH ERROR LOGS"),
        Statement::Flush {
            location: None,
            object_type: FlushType::ErrorLogs,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH NO_WRITE_TO_BINLOG GENERAL LOGS"),
        Statement::Flush {
            location: Some(FlushLocation::NoWriteToBinlog),
            object_type: FlushType::GeneralLogs,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH RELAY LOGS FOR CHANNEL test"),
        Statement::Flush {
            location: None,
            object_type: FlushType::RelayLogs,
            channel: Some("test".to_string()),
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH LOCAL SLOW LOGS"),
        Statement::Flush {
            location: Some(FlushLocation::Local),
            object_type: FlushType::SlowLogs,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH TABLES `mek`.`table1`, table2"),
        Statement::Flush {
            location: None,
            object_type: FlushType::Tables,
            channel: None,
            read_lock: false,
            export: false,
            tables: vec![
                ObjectName::from(vec![
                    Ident {
                        value: "mek".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    },
                    Ident {
                        value: "table1".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    }
                ]),
                ObjectName::from(vec![Ident {
                    value: "table2".to_string(),
                    quote_style: None,
                    span: Span::empty(),
                }])
            ]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH TABLES WITH READ LOCK"),
        Statement::Flush {
            location: None,
            object_type: FlushType::Tables,
            channel: None,
            read_lock: true,
            export: false,
            tables: vec![]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH TABLES `mek`.`table1`, table2 WITH READ LOCK"),
        Statement::Flush {
            location: None,
            object_type: FlushType::Tables,
            channel: None,
            read_lock: true,
            export: false,
            tables: vec![
                ObjectName::from(vec![
                    Ident {
                        value: "mek".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    },
                    Ident {
                        value: "table1".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    }
                ]),
                ObjectName::from(vec![Ident {
                    value: "table2".to_string(),
                    quote_style: None,
                    span: Span::empty(),
                }])
            ]
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("FLUSH TABLES `mek`.`table1`, table2 FOR EXPORT"),
        Statement::Flush {
            location: None,
            object_type: FlushType::Tables,
            channel: None,
            read_lock: false,
            export: true,
            tables: vec![
                ObjectName::from(vec![
                    Ident {
                        value: "mek".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    },
                    Ident {
                        value: "table1".to_string(),
                        quote_style: Some('`'),
                        span: Span::empty(),
                    }
                ]),
                ObjectName::from(vec![Ident {
                    value: "table2".to_string(),
                    quote_style: None,
                    span: Span::empty(),
                }])
            ]
        }
    );
}

#[test]
fn parse_show_columns() {
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLUMNS FROM mytable"),
        Statement::ShowColumns {
            extended: false,
            full: false,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mytable")])),
                }),
                filter_position: None,
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLUMNS FROM mydb.mytable"),
        Statement::ShowColumns {
            extended: false,
            full: false,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![
                        Ident::new("mydb"),
                        Ident::new("mytable")
                    ])),
                }),
                filter_position: None,
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW EXTENDED COLUMNS FROM mytable"),
        Statement::ShowColumns {
            extended: true,
            full: false,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mytable")])),
                }),
                filter_position: None,
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW FULL COLUMNS FROM mytable"),
        Statement::ShowColumns {
            extended: false,
            full: true,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mytable")])),
                }),
                filter_position: None,
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLUMNS FROM mytable LIKE 'pattern'"),
        Statement::ShowColumns {
            extended: false,
            full: false,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mytable")])),
                }),
                filter_position: Some(ShowStatementFilterPosition::Suffix(
                    ShowStatementFilter::Like("pattern".into())
                )),
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLUMNS FROM mytable WHERE 1 = 2"),
        Statement::ShowColumns {
            extended: false,
            full: false,
            show_options: ShowStatementOptions {
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mytable")])),
                }),
                filter_position: Some(ShowStatementFilterPosition::Suffix(
                    ShowStatementFilter::Where(mysql_and_generic().verified_expr("1 = 2"))
                )),
                limit_from: None,
                limit: None,
                starts_with: None,
            }
        }
    );
    mysql_and_generic()
        .one_statement_parses_to("SHOW FIELDS FROM mytable", "SHOW COLUMNS FROM mytable");
    mysql_and_generic()
        .one_statement_parses_to("SHOW COLUMNS IN mytable", "SHOW COLUMNS IN mytable");
    mysql_and_generic()
        .one_statement_parses_to("SHOW FIELDS IN mytable", "SHOW COLUMNS IN mytable");
    mysql_and_generic().one_statement_parses_to(
        "SHOW COLUMNS FROM mytable FROM mydb",
        "SHOW COLUMNS FROM mydb.mytable",
    );
}

#[test]
fn parse_show_process_list() {
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW PROCESSLIST"),
        Statement::ShowProcessList { full: false }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW FULL PROCESSLIST"),
        Statement::ShowProcessList { full: true }
    );
}

#[test]
fn parse_show_status() {
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW SESSION STATUS LIKE 'ssl_cipher'"),
        Statement::ShowStatus {
            filter: Some(ShowStatementFilter::Like("ssl_cipher".into())),
            session: true,
            global: false
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW GLOBAL STATUS LIKE 'ssl_cipher'"),
        Statement::ShowStatus {
            filter: Some(ShowStatementFilter::Like("ssl_cipher".into())),
            session: false,
            global: true
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW STATUS WHERE value = 2"),
        Statement::ShowStatus {
            filter: Some(ShowStatementFilter::Where(
                mysql_and_generic().verified_expr("value = 2")
            )),
            session: false,
            global: false
        }
    );
}

#[test]
fn parse_show_tables() {
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW TABLES"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: false,
            full: false,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: None,
                filter_position: None
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW TABLES FROM mydb"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: false,
            full: false,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: Some(ShowStatementIn {
                    clause: ShowStatementInClause::FROM,
                    parent_type: None,
                    parent_name: Some(ObjectName::from(vec![Ident::new("mydb")])),
                }),
                filter_position: None
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW EXTENDED TABLES"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: true,
            full: false,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: None,
                filter_position: None
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW FULL TABLES"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: false,
            full: true,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: None,
                filter_position: None
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW TABLES LIKE 'pattern'"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: false,
            full: false,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: None,
                filter_position: Some(ShowStatementFilterPosition::Suffix(
                    ShowStatementFilter::Like("pattern".into())
                ))
            }
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW TABLES WHERE 1 = 2"),
        Statement::ShowTables {
            terse: false,
            history: false,
            extended: false,
            full: false,
            external: false,
            show_options: ShowStatementOptions {
                starts_with: None,
                limit: None,
                limit_from: None,
                show_in: None,
                filter_position: Some(ShowStatementFilterPosition::Suffix(
                    ShowStatementFilter::Where(mysql_and_generic().verified_expr("1 = 2"))
                ))
            }
        }
    );
    mysql_and_generic().verified_stmt("SHOW TABLES IN mydb");
    mysql_and_generic().verified_stmt("SHOW TABLES FROM mydb");
}

#[test]
fn parse_show_extended_full() {
    assert!(mysql_and_generic()
        .parse_sql_statements("SHOW EXTENDED FULL TABLES")
        .is_ok());
    assert!(mysql_and_generic()
        .parse_sql_statements("SHOW EXTENDED FULL COLUMNS FROM mytable")
        .is_ok());
    // SHOW EXTENDED/FULL can only be used with COLUMNS and TABLES
    assert!(mysql_and_generic()
        .parse_sql_statements("SHOW EXTENDED FULL CREATE TABLE mytable")
        .is_err());
    assert!(mysql_and_generic()
        .parse_sql_statements("SHOW EXTENDED FULL COLLATION")
        .is_err());
    assert!(mysql_and_generic()
        .parse_sql_statements("SHOW EXTENDED FULL VARIABLES")
        .is_err());
}

#[test]
fn parse_show_create() {
    let obj_name = ObjectName::from(vec![Ident::new("myident")]);

    for obj_type in &[
        ShowCreateObject::Table,
        ShowCreateObject::Trigger,
        ShowCreateObject::Event,
        ShowCreateObject::Function,
        ShowCreateObject::Procedure,
        ShowCreateObject::View,
    ] {
        assert_eq!(
            mysql_and_generic().verified_stmt(format!("SHOW CREATE {obj_type} myident").as_str()),
            Statement::ShowCreate {
                obj_type: *obj_type,
                obj_name: obj_name.clone(),
            }
        );
    }
}

#[test]
fn mysql_ctas_duplicate_is_one_create_query_fact_with_real_span_and_roundtrip() {
    for (modifier, expected) in [
        ("IGNORE", MySqlCreateTableDuplicate::Ignore),
        ("REPLACE", MySqlCreateTableDuplicate::Replace),
    ] {
        for tail in [
            "AS SELECT 1 AS id",
            "SELECT 1 AS id",
            "AS (SELECT 1 AS id)",
            "WITH q AS (SELECT 1 AS id) SELECT id FROM q",
        ] {
            let sql =
                format!("CREATE TEMPORARY TABLE ctas_table(id INT PRIMARY KEY) {modifier} {tail}");
            let statements = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, &sql).unwrap();
            let Statement::CreateTable(create) = &statements[0] else {
                panic!("{sql}");
            };
            assert_eq!(create.mysql_on_duplicate, Some(expected));
            assert!(create.query.is_some());
            assert!(!create.or_replace);
            assert!(create.temporary);
            assert_ne!(create.span(), Span::empty());
            create.validate_source_order().unwrap();
            let roundtrip = statements[0].to_string();
            let reparsed =
                sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, &roundtrip).unwrap();
            let Statement::CreateTable(reparsed) = &reparsed[0] else {
                panic!("{roundtrip}");
            };
            assert_eq!(reparsed.mysql_on_duplicate, Some(expected));
            assert_eq!(
                reparsed.query.as_ref().unwrap().to_string(),
                create.query.as_ref().unwrap().to_string()
            );
            #[cfg(feature = "serde")]
            assert_eq!(
                serde_json::from_str::<Statement>(&serde_json::to_string(&statements[0]).unwrap())
                    .unwrap(),
                statements[0]
            );
            #[cfg(feature = "visitor")]
            {
                let mut names = Vec::new();
                let outcome = sqlparser::ast::visit_relations(&statements[0], |name| {
                    names.push(name.to_string());
                    std::ops::ControlFlow::<()>::Continue(())
                });
                assert!(matches!(outcome, std::ops::ControlFlow::Continue(())));
                assert!(names.iter().any(|name| name == "ctas_table"));
            }
        }
    }
    for sql in [
        "CREATE TABLE bad IGNORE",
        "CREATE TABLE bad REPLACE LIKE source",
        "CREATE TABLE bad IGNORE REPLACE SELECT 1",
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(),
            "{sql}"
        );
    }
    for dialect in [
        &GenericDialect {} as &dyn sqlparser::dialect::Dialect,
        &sqlparser::dialect::PostgreSqlDialect {},
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(dialect, "CREATE TABLE bad IGNORE SELECT 1")
                .is_err()
        );
        assert!(
            sqlparser::parser::Parser::parse_sql(dialect, "CREATE TABLE bad REPLACE SELECT 1")
                .is_err()
        );
    }
}

#[test]
fn parse_show_collation() {
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLLATION"),
        Statement::ShowCollation { filter: None }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLLATION LIKE 'pattern'"),
        Statement::ShowCollation {
            filter: Some(ShowStatementFilter::Like("pattern".into())),
        }
    );
    assert_eq!(
        mysql_and_generic().verified_stmt("SHOW COLLATION WHERE 1 = 2"),
        Statement::ShowCollation {
            filter: Some(ShowStatementFilter::Where(
                mysql_and_generic().verified_expr("1 = 2")
            )),
        }
    );
}

#[test]
fn parse_use() {
    let valid_object_names = [
        "mydb",
        "SCHEMA",
        "DATABASE",
        "CATALOG",
        "WAREHOUSE",
        "DEFAULT",
    ];
    let quote_styles = ['\'', '"', '`'];
    for object_name in &valid_object_names {
        // Test single identifier without quotes
        assert_eq!(
            mysql_and_generic().verified_stmt(&format!("USE {object_name}")),
            Statement::Use(Use::Object(ObjectName::from(vec![Ident::new(
                object_name.to_string()
            )])))
        );
        for &quote in &quote_styles {
            // Test single identifier with different type of quotes
            assert_eq!(
                mysql_and_generic().verified_stmt(&format!("USE {quote}{object_name}{quote}")),
                Statement::Use(Use::Object(ObjectName::from(vec![Ident::with_quote(
                    quote,
                    object_name.to_string(),
                )])))
            );
        }
    }
}

#[test]
fn parse_set_variables() {
    mysql_and_generic().verified_stmt("SET sql_mode = CONCAT(@@sql_mode, ',STRICT_TRANS_TABLES')");
    assert_eq!(
        mysql_and_generic().verified_stmt("SET LOCAL autocommit = 1"),
        Statement::Set(Set::SingleAssignment {
            scope: Some(ContextModifier::Local),
            hivevar: false,
            variable: ObjectName::from(vec!["autocommit".into()]),
            values: vec![Expr::value(number("1"))],
        })
    );
}

#[test]
fn parse_create_table_auto_increment() {
    let sql = "CREATE TABLE foo (bar INT PRIMARY KEY AUTO_INCREMENT)";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::new("bar"),
                    data_type: DataType::Int(None),
                    options: vec![
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::PrimaryKey(PrimaryKeyConstraint {
                                name: None,
                                index_name: None,
                                index_type: None,
                                columns: vec![],
                                index_options: vec![],
                                characteristics: None,
                            }),
                        },
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::DialectSpecific(vec![Token::make_keyword(
                                "AUTO_INCREMENT"
                            )]),
                        },
                    ],
                }],
                columns
            );
        }
        _ => unreachable!(),
    }
}

/// if `unique_index_type_display` is `Some` create `TableConstraint::Unique`
///  otherwise create `TableConstraint::Primary`
fn table_constraint_unique_primary_ctor(
    name: Option<Ident>,
    index_name: Option<Ident>,
    index_type: Option<IndexType>,
    columns: Vec<Ident>,
    index_options: Vec<IndexOption>,
    characteristics: Option<ConstraintCharacteristics>,
    unique_index_type_display: Option<KeyOrIndexDisplay>,
) -> TableConstraint {
    let columns = columns
        .into_iter()
        .map(|ident| IndexColumn {
            column: OrderByExpr {
                expr: Expr::Identifier(ident),
                options: OrderByOptions {
                    asc: None,
                    nulls_first: None,
                },
                with_fill: None,
            },
            operator_class: None,
        })
        .collect();
    match unique_index_type_display {
        Some(index_type_display) => UniqueConstraint {
            name,
            index_name,
            index_type_display,
            index_type,
            columns,
            index_options,
            characteristics,
            nulls_distinct: NullsDistinctOption::None,
        }
        .into(),
        None => PrimaryKeyConstraint {
            name,
            index_name,
            index_type,
            columns,
            index_options,
            characteristics,
        }
        .into(),
    }
}

#[test]
fn parse_create_table_primary_and_unique_key() {
    let sqls = ["UNIQUE KEY", "PRIMARY KEY"]
        .map(|key_ty| format!("CREATE TABLE foo (id INT PRIMARY KEY AUTO_INCREMENT, bar INT NOT NULL, CONSTRAINT bar_key {key_ty} (bar))"));

    let index_type_display = [Some(KeyOrIndexDisplay::Key), None];

    for (sql, index_type_display) in sqls.iter().zip(index_type_display) {
        match mysql().one_statement_parses_to(sql, "") {
            Statement::CreateTable(CreateTable {
                name,
                columns,
                constraints,
                ..
            }) => {
                assert_eq!(name.to_string(), "foo");

                let expected_constraint = table_constraint_unique_primary_ctor(
                    Some(Ident::new("bar_key")),
                    None,
                    None,
                    vec![Ident::new("bar")],
                    vec![],
                    None,
                    index_type_display,
                );
                assert_eq!(vec![expected_constraint], constraints);

                assert_eq!(
                    vec![
                        ColumnDef {
                            name: Ident::new("id"),
                            data_type: DataType::Int(None),
                            options: vec![
                                ColumnOptionDef {
                                    name: None,
                                    option: ColumnOption::PrimaryKey(PrimaryKeyConstraint {
                                        name: None,
                                        index_name: None,
                                        index_type: None,
                                        columns: vec![],
                                        index_options: vec![],
                                        characteristics: None,
                                    }),
                                },
                                ColumnOptionDef {
                                    name: None,
                                    option: ColumnOption::DialectSpecific(vec![
                                        Token::make_keyword("AUTO_INCREMENT")
                                    ]),
                                },
                            ],
                        },
                        ColumnDef {
                            name: Ident::new("bar"),
                            data_type: DataType::Int(None),
                            options: vec![ColumnOptionDef {
                                name: None,
                                option: ColumnOption::NotNull,
                            },],
                        },
                    ],
                    columns
                );
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn parse_create_table_primary_and_unique_key_with_index_options() {
    let sqls = ["UNIQUE INDEX", "PRIMARY KEY"]
        .map(|key_ty| format!("CREATE TABLE foo (bar INT, var INT, CONSTRAINT constr {key_ty} index_name (bar, var) USING HASH COMMENT 'yes, ' USING BTREE COMMENT 'MySQL allows')"));

    let index_type_display = [Some(KeyOrIndexDisplay::Index), None];

    for (sql, index_type_display) in sqls.iter().zip(index_type_display) {
        match mysql_and_generic().one_statement_parses_to(sql, "") {
            Statement::CreateTable(CreateTable {
                name, constraints, ..
            }) => {
                assert_eq!(name.to_string(), "foo");

                let expected_constraint = table_constraint_unique_primary_ctor(
                    Some(Ident::new("constr")),
                    Some(Ident::new("index_name")),
                    None,
                    vec![Ident::new("bar"), Ident::new("var")],
                    vec![
                        IndexOption::Using(IndexType::Hash),
                        IndexOption::Comment("yes, ".into()),
                        IndexOption::Using(IndexType::BTree),
                        IndexOption::Comment("MySQL allows".into()),
                    ],
                    None,
                    index_type_display,
                );
                assert_eq!(vec![expected_constraint], constraints);
            }
            _ => unreachable!(),
        }

        mysql_and_generic().verified_stmt(sql);
    }
}

#[test]
fn parse_prefix_key_part() {
    let expected = vec![FunctionArg::Unnamed(FunctionArgExpr::Expr(Expr::value(
        number("10"),
    )))];
    for (sql, canonical) in [
        (
            "CREATE INDEX idx_index ON t(textcol(10))",
            "CREATE INDEX idx_index ON t (textcol(10))",
        ),
        (
            "ALTER TABLE tab ADD INDEX idx_index (textcol(10))",
            "ALTER TABLE tab ADD INDEX idx_index (textcol(10))",
        ),
        (
            "ALTER TABLE tab ADD PRIMARY KEY (textcol(10))",
            "ALTER TABLE tab ADD PRIMARY KEY (textcol(10))",
        ),
        (
            "ALTER TABLE tab ADD UNIQUE KEY (textcol(10))",
            "ALTER TABLE tab ADD UNIQUE KEY (textcol(10))",
        ),
        (
            "ALTER TABLE tab ADD UNIQUE KEY (textcol(10))",
            "ALTER TABLE tab ADD UNIQUE KEY (textcol(10))",
        ),
        (
            "ALTER TABLE tab ADD FULLTEXT INDEX (textcol(10))",
            "ALTER TABLE tab ADD FULLTEXT INDEX (textcol(10))",
        ),
        (
            "CREATE TABLE t (textcol TEXT, INDEX idx_index (textcol(10)))",
            "CREATE TABLE t (textcol TEXT, INDEX idx_index (textcol(10)))",
        ),
    ] {
        match index_column(mysql_and_generic().one_statement_parses_to(sql, canonical)) {
            Expr::Function(Function {
                name,
                args: FunctionArguments::List(FunctionArgumentList { args, .. }),
                ..
            }) => {
                assert_eq!(name.to_string(), "textcol");
                assert_eq!(args, expected);
            }
            expr => panic!("unexpected expression {expr} for {sql}"),
        }
    }
}

#[test]
fn test_functional_key_part() {
    assert_eq!(
        index_column(mysql_and_generic().one_statement_parses_to(
            "CREATE INDEX idx_index ON t((col COLLATE utf8mb4_bin) DESC)",
            "CREATE INDEX idx_index ON t ((col COLLATE utf8mb4_bin) DESC)",
        )),
        Expr::Nested(Box::new(Expr::Collate {
            expr: Box::new(Expr::Identifier("col".into())),
            collation: ObjectName(vec![sqlparser::ast::ObjectNamePart::Identifier(
                Ident::new("utf8mb4_bin")
            )]),
        }))
    );
    assert_eq!(
        index_column(mysql_and_generic().verified_stmt(
            r#"CREATE TABLE t (jsoncol JSON, PRIMARY KEY ((CAST(col ->> '$.id' AS UNSIGNED)) ASC))"#
        )),
        Expr::Nested(Box::new(Expr::Cast {
            kind: CastKind::Cast,
            expr: Box::new(Expr::BinaryOp {
                left: Box::new(Expr::Identifier(Ident::new("col"))),
                op: BinaryOperator::LongArrow,
                right: Box::new(Expr::Value(
                    Value::SingleQuotedString("$.id".to_string()).with_empty_span()
                )),
            }),
            data_type: DataType::Unsigned,
            array: false,
            format: None,
        })),
    );
    assert_eq!(
        index_column(mysql_and_generic().verified_stmt(
            r#"CREATE TABLE t (jsoncol JSON, PRIMARY KEY ((CAST(col ->> '$.fields' AS UNSIGNED ARRAY)) ASC))"#
        )),
        Expr::Nested(Box::new(Expr::Cast {
            kind: CastKind::Cast,
            expr: Box::new(Expr::BinaryOp {
                left: Box::new(Expr::Identifier(Ident::new("col"))),
                op: BinaryOperator::LongArrow,
                right: Box::new(Expr::Value(
                    Value::SingleQuotedString("$.fields".to_string()).with_empty_span()
                )),
            }),
            data_type: DataType::Unsigned,
            array: true,
            format: None,
        })),
    );
}

#[test]
fn parse_create_table_primary_and_unique_key_with_index_type() {
    let sqls = ["UNIQUE", "PRIMARY KEY"].map(|key_ty| {
        format!("CREATE TABLE foo (bar INT, {key_ty} index_name USING BTREE (bar) USING HASH)")
    });

    let index_type_display = [Some(KeyOrIndexDisplay::None), None];

    for (sql, index_type_display) in sqls.iter().zip(index_type_display) {
        match mysql_and_generic().one_statement_parses_to(sql, "") {
            Statement::CreateTable(CreateTable {
                name, constraints, ..
            }) => {
                assert_eq!(name.to_string(), "foo");

                let expected_constraint = table_constraint_unique_primary_ctor(
                    None,
                    Some(Ident::new("index_name")),
                    Some(IndexType::BTree),
                    vec![Ident::new("bar")],
                    vec![IndexOption::Using(IndexType::Hash)],
                    None,
                    index_type_display,
                );
                assert_eq!(vec![expected_constraint], constraints);
            }
            _ => unreachable!(),
        }
        mysql_and_generic().verified_stmt(sql);
    }

    let sql = "CREATE TABLE foo (bar INT, UNIQUE INDEX index_name USING BTREE (bar) USING HASH)";
    mysql_and_generic().verified_stmt(sql);
    let sql = "CREATE TABLE foo (bar INT, PRIMARY KEY index_name USING BTREE (bar) USING HASH)";
    mysql_and_generic().verified_stmt(sql);
}

#[test]
fn parse_create_table_primary_and_unique_key_characteristic_test() {
    let sqls = ["UNIQUE INDEX", "PRIMARY KEY"]
        .map(|key_ty| format!("CREATE TABLE x (y INT, CONSTRAINT constr {key_ty} (y) NOT DEFERRABLE INITIALLY IMMEDIATE)"));
    for sql in &sqls {
        mysql_and_generic().verified_stmt(sql);
    }
}

#[test]
fn parse_create_table_column_key_options() {
    mysql_and_generic().verified_stmt("CREATE TABLE foo (x INT UNIQUE KEY)");
    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE foo (x INT KEY)",
        "CREATE TABLE foo (x INT PRIMARY KEY)",
    );
}

#[test]
fn parse_create_table_comment() {
    let without_equal = "CREATE TABLE foo (bar INT) COMMENT 'baz'";
    let with_equal = "CREATE TABLE foo (bar INT) COMMENT = 'baz'";

    for (sql, expected_comment) in [
        (without_equal, CommentDef::WithoutEq("baz".to_string())),
        (with_equal, CommentDef::WithEq("baz".to_string())),
    ] {
        match mysql().verified_stmt(sql) {
            Statement::CreateTable(CreateTable {
                name,
                comment,
                table_options,
                ..
            }) => {
                assert_eq!(name.to_string(), "foo");
                assert_eq!(comment, Some(expected_comment));
                match table_options {
                    CreateTableOptions::Plain(options) => assert!(options.is_empty()),
                    _ => unreachable!(),
                }
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn parse_create_table_auto_increment_offset() {
    let sql =
        "CREATE TABLE foo (bar INT NOT NULL AUTO_INCREMENT) ENGINE = InnoDB AUTO_INCREMENT = 123";

    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable {
            name,
            table_options,
            ..
        }) => {
            assert_eq!(name.to_string(), "foo");

            let plain_options = match table_options {
                CreateTableOptions::Plain(options) => options,
                _ => unreachable!(),
            };

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("AUTO_INCREMENT"),
                value: Expr::Value(test_utils::number("123").with_empty_span())
            }));
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_multiple_options_order_independent() {
    let sql1 = "CREATE TABLE mytable (id INT) ENGINE=InnoDB ROW_FORMAT=DYNAMIC KEY_BLOCK_SIZE=8 COMMENT='abc'";
    let sql2 = "CREATE TABLE mytable (id INT) KEY_BLOCK_SIZE=8 COMMENT='abc' ENGINE=InnoDB ROW_FORMAT=DYNAMIC";
    let sql3 = "CREATE TABLE mytable (id INT) ROW_FORMAT=DYNAMIC KEY_BLOCK_SIZE=8 COMMENT='abc' ENGINE=InnoDB";

    for sql in [sql1, sql2, sql3] {
        match mysql().parse_sql_statements(sql).unwrap().pop().unwrap() {
            Statement::CreateTable(CreateTable {
                name,
                table_options,
                comment,
                ..
            }) => {
                assert_eq!(name.to_string(), "mytable");

                let plain_options = match table_options {
                    CreateTableOptions::Plain(options) => options,
                    _ => unreachable!(),
                };

                assert!(plain_options.contains(&SqlOption::NamedParenthesizedList(
                    NamedParenthesizedList {
                        key: Ident::new("ENGINE"),
                        name: Some(Ident::new("InnoDB")),
                        values: vec![]
                    }
                )));

                assert!(plain_options.contains(&SqlOption::KeyValue {
                    key: Ident::new("KEY_BLOCK_SIZE"),
                    value: Expr::Value(test_utils::number("8").with_empty_span())
                }));

                assert_eq!(comment, Some(CommentDef::WithEq("abc".to_owned())));
                assert!(!plain_options
                    .iter()
                    .any(|option| matches!(option, SqlOption::Comment(_))));

                assert!(plain_options.contains(&SqlOption::KeyValue {
                    key: Ident::new("ROW_FORMAT"),
                    value: Expr::Identifier(Ident::new("DYNAMIC".to_owned()))
                }));
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn parse_create_table_with_all_table_options() {
    let sql = "CREATE TABLE foo (bar INT NOT NULL AUTO_INCREMENT) ENGINE = InnoDB AUTO_INCREMENT = 123 DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_0900_ai_ci INSERT_METHOD = FIRST KEY_BLOCK_SIZE = 8 ROW_FORMAT = DYNAMIC DATA DIRECTORY = '/var/lib/mysql/data' INDEX DIRECTORY = '/var/lib/mysql/index' PACK_KEYS = 1 STATS_AUTO_RECALC = 1 STATS_PERSISTENT = 0 STATS_SAMPLE_PAGES = 128 DELAY_KEY_WRITE = 1 COMPRESSION = 'ZLIB' ENCRYPTION = 'Y' MAX_ROWS = 10000 MIN_ROWS = 10 AUTOEXTEND_SIZE = 64 AVG_ROW_LENGTH = 128 CHECKSUM = 1 CONNECTION = 'mysql://localhost' ENGINE_ATTRIBUTE = 'primary' PASSWORD = 'secure_password' SECONDARY_ENGINE_ATTRIBUTE = 'secondary_attr' START TRANSACTION TABLESPACE my_tablespace STORAGE DISK UNION = (table1, table2, table3)";

    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable {
            name,
            table_options,
            ..
        }) => {
            assert_eq!(name, vec![Ident::new("foo".to_owned())].into());

            let plain_options = match table_options {
                CreateTableOptions::Plain(options) => options,
                _ => unreachable!(),
            };

            assert!(plain_options.contains(&SqlOption::NamedParenthesizedList(
                NamedParenthesizedList {
                    key: Ident::new("ENGINE"),
                    name: Some(Ident::new("InnoDB")),
                    values: vec![]
                }
            )));

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("COLLATE"),
                value: Expr::Identifier(Ident::new("utf8mb4_0900_ai_ci".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("DEFAULT CHARSET"),
                value: Expr::Identifier(Ident::new("utf8mb4".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("AUTO_INCREMENT"),
                value: Expr::value(test_utils::number("123"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("KEY_BLOCK_SIZE"),
                value: Expr::value(test_utils::number("8"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("ROW_FORMAT"),
                value: Expr::Identifier(Ident::new("DYNAMIC".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("PACK_KEYS"),
                value: Expr::value(test_utils::number("1"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("STATS_AUTO_RECALC"),
                value: Expr::value(test_utils::number("1"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("STATS_PERSISTENT"),
                value: Expr::value(test_utils::number("0"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("STATS_SAMPLE_PAGES"),
                value: Expr::value(test_utils::number("128"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("STATS_SAMPLE_PAGES"),
                value: Expr::value(test_utils::number("128"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("INSERT_METHOD"),
                value: Expr::Identifier(Ident::new("FIRST".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("COMPRESSION"),
                value: Expr::value(Value::SingleQuotedString("ZLIB".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("ENCRYPTION"),
                value: Expr::value(Value::SingleQuotedString("Y".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("MAX_ROWS"),
                value: Expr::value(test_utils::number("10000"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("MIN_ROWS"),
                value: Expr::value(test_utils::number("10"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("AUTOEXTEND_SIZE"),
                value: Expr::value(test_utils::number("64"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("AVG_ROW_LENGTH"),
                value: Expr::value(test_utils::number("128"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("CHECKSUM"),
                value: Expr::value(test_utils::number("1"))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("CONNECTION"),
                value: Expr::value(Value::SingleQuotedString("mysql://localhost".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("ENGINE_ATTRIBUTE"),
                value: Expr::value(Value::SingleQuotedString("primary".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("PASSWORD"),
                value: Expr::value(Value::SingleQuotedString("secure_password".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("SECONDARY_ENGINE_ATTRIBUTE"),
                value: Expr::value(Value::SingleQuotedString("secondary_attr".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::Ident(Ident::new(
                "START TRANSACTION".to_owned()
            ))));
            assert!(
                plain_options.contains(&SqlOption::TableSpace(TablespaceOption {
                    name: "my_tablespace".to_string(),
                    storage: Some(StorageType::Disk),
                }))
            );

            assert!(plain_options.contains(&SqlOption::NamedParenthesizedList(
                NamedParenthesizedList {
                    key: Ident::new("UNION"),
                    name: None,
                    values: vec![
                        Ident::new("table1".to_string()),
                        Ident::new("table2".to_string()),
                        Ident::new("table3".to_string())
                    ]
                }
            )));

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("DATA DIRECTORY"),
                value: Expr::value(Value::SingleQuotedString("/var/lib/mysql/data".to_owned()))
            }));
            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("INDEX DIRECTORY"),
                value: Expr::value(Value::SingleQuotedString("/var/lib/mysql/index".to_owned()))
            }));
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_set_enum() {
    let sql = "CREATE TABLE foo (bar SET('a', 'b'), baz ENUM('a', 'b'))";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![
                    ColumnDef {
                        name: Ident::new("bar"),
                        data_type: DataType::Set(vec!["a".to_string(), "b".to_string()]),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("baz"),
                        data_type: DataType::Enum(
                            vec![
                                EnumMember::Name("a".to_string()),
                                EnumMember::Name("b".to_string())
                            ],
                            None
                        ),
                        options: vec![],
                    }
                ],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_engine_default_charset() {
    let sql = "CREATE TABLE foo (id INT(11)) ENGINE = InnoDB DEFAULT CHARSET = utf8mb3";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable {
            name,
            columns,
            table_options,
            ..
        }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::new("id"),
                    data_type: DataType::Int(Some(11)),
                    options: vec![],
                },],
                columns
            );

            let plain_options = match table_options {
                CreateTableOptions::Plain(options) => options,
                _ => unreachable!(),
            };

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("DEFAULT CHARSET"),
                value: Expr::Identifier(Ident::new("utf8mb3".to_owned()))
            }));

            assert!(plain_options.contains(&SqlOption::NamedParenthesizedList(
                NamedParenthesizedList {
                    key: Ident::new("ENGINE"),
                    name: Some(Ident::new("InnoDB")),
                    values: vec![]
                }
            )));
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_collate() {
    let sql = "CREATE TABLE foo (id INT(11)) COLLATE = utf8mb4_0900_ai_ci";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable {
            name,
            columns,
            table_options,
            ..
        }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::new("id"),
                    data_type: DataType::Int(Some(11)),
                    options: vec![],
                },],
                columns
            );

            let plain_options = match table_options {
                CreateTableOptions::Plain(options) => options,
                _ => unreachable!(),
            };

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("COLLATE"),
                value: Expr::Identifier(Ident::new("utf8mb4_0900_ai_ci".to_owned()))
            }));
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_both_options_and_as_query() {
    let sql = "CREATE TABLE foo (id INT(11)) ENGINE = InnoDB DEFAULT CHARSET = utf8mb3 COLLATE = utf8mb4_0900_ai_ci AS SELECT 1";
    match mysql_and_generic().verified_stmt(sql) {
        Statement::CreateTable(CreateTable {
            name,
            query,
            table_options,
            ..
        }) => {
            assert_eq!(name.to_string(), "foo");

            let plain_options = match table_options {
                CreateTableOptions::Plain(options) => options,
                _ => unreachable!(),
            };

            assert!(plain_options.contains(&SqlOption::KeyValue {
                key: Ident::new("COLLATE"),
                value: Expr::Identifier(Ident::new("utf8mb4_0900_ai_ci".to_owned()))
            }));

            assert_eq!(
                query.unwrap().body.as_select().unwrap().projection,
                vec![SelectItem::UnnamedExpr(Expr::Value(
                    (number("1")).with_empty_span()
                ))]
            );
        }
        _ => unreachable!(),
    }

    let sql =
        r"CREATE TABLE foo (id INT(11)) ENGINE = InnoDB AS SELECT 1 DEFAULT CHARSET = utf8mb3";
    // Both reject trailing table options. MySQL reserves DEFAULT at this
    // query frontier; Generic may consume it as an alias before CHARSET.
    // Their diagnostic text is not a shared dialect contract.
    for dialect in [mysql(), TestedDialects::new(vec![Box::new(GenericDialect {})])] {
        assert!(matches!(
            dialect.parse_sql_statements(sql),
            Err(ParserError::ParserError(_))
        ));
    }
}

#[test]
fn parse_create_table_comment_character_set() {
    let sql = "CREATE TABLE foo (s TEXT CHARACTER SET utf8mb4 COMMENT 'comment')";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::new("s"),
                    data_type: DataType::Text,
                    options: vec![
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::CharacterSet(ObjectName::from(vec![Ident::new(
                                "utf8mb4"
                            )]))
                        },
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::Comment("comment".to_string())
                        }
                    ],
                },],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_gencol() {
    let sql_default = "CREATE TABLE t1 (a INT, b INT GENERATED ALWAYS AS (a * 2))";
    mysql_and_generic().verified_stmt(sql_default);

    let sql_virt = "CREATE TABLE t1 (a INT, b INT GENERATED ALWAYS AS (a * 2) VIRTUAL)";
    mysql_and_generic().verified_stmt(sql_virt);

    let sql_stored = "CREATE TABLE t1 (a INT, b INT GENERATED ALWAYS AS (a * 2) STORED)";
    mysql_and_generic().verified_stmt(sql_stored);

    mysql_and_generic().verified_stmt("CREATE TABLE t1 (a INT, b INT AS (a * 2))");
    mysql_and_generic().verified_stmt("CREATE TABLE t1 (a INT, b INT AS (a * 2) VIRTUAL)");
    mysql_and_generic().verified_stmt("CREATE TABLE t1 (a INT, b INT AS (a * 2) STORED)");
}

#[test]
fn parse_create_table_options_comma_separated() {
    let sql = "CREATE TABLE t (x INT) DEFAULT CHARSET = utf8mb4, ENGINE = InnoDB , AUTO_INCREMENT 1 DATA DIRECTORY '/var/lib/mysql/data'";
    let canonical = "CREATE TABLE t (x INT) DEFAULT CHARSET = utf8mb4 ENGINE = InnoDB AUTO_INCREMENT = 1 DATA DIRECTORY = '/var/lib/mysql/data'";
    mysql_and_generic().one_statement_parses_to(sql, canonical);
}

#[test]
fn parse_quote_identifiers() {
    let sql = "CREATE TABLE `PRIMARY` (`BEGIN` INT PRIMARY KEY)";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "`PRIMARY`");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::with_quote('`', "BEGIN"),
                    data_type: DataType::Int(None),
                    options: vec![ColumnOptionDef {
                        name: None,
                        option: ColumnOption::PrimaryKey(PrimaryKeyConstraint {
                            name: None,
                            index_name: None,
                            index_type: None,
                            columns: vec![],
                            index_options: vec![],
                            characteristics: None,
                        }),
                    }],
                }],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_escaped_quote_identifiers_with_escape() {
    let sql = "SELECT `quoted `` identifier`";
    assert_eq!(
        TestedDialects::new(vec![Box::new(MySqlDialect {})]).verified_stmt(sql),
        Statement::Query(Box::new(Query {
            with: None,
            body: Box::new(SetExpr::Select(Box::new(Select {
                select_token: AttachedToken::empty(),
                optimizer_hints: vec![],
                distinct: None,
                select_modifiers: None,
                top: None,
                top_before_distinct: false,
                projection: vec![SelectItem::UnnamedExpr(Expr::Identifier(Ident {
                    value: "quoted ` identifier".into(),
                    quote_style: Some('`'),
                    span: Span::empty(),
                }))],
                exclude: None,
                into: None,
                from: vec![],
                lateral_views: vec![],
                prewhere: None,
                selection: None,
                group_by: GroupByExpr::Expressions(vec![], vec![]),
                cluster_by: vec![],
                distribute_by: vec![],
                sort_by: vec![],
                having: None,
                named_window: vec![],
                qualify: None,
                window_before_qualify: false,
                value_table_mode: None,
                connect_by: vec![],
                flavor: SelectFlavor::Standard,
            }))),
            order_by: None,
            limit_clause: None,
            fetch: None,
            locks: vec![],
            for_clause: None,
            settings: None,
            format_clause: None,
            pipe_operators: vec![],
        }))
    );
}

#[test]
fn parse_escaped_quote_identifiers_with_no_escape() {
    let sql = "SELECT `quoted `` identifier`";
    assert_eq!(
        TestedDialects::new_with_options(
            vec![Box::new(MySqlDialect {})],
            ParserOptions {
                trailing_commas: false,
                unescape: false,
                require_semicolon_stmt_delimiter: true,
            }
        )
        .verified_stmt(sql),
        Statement::Query(Box::new(Query {
            with: None,
            body: Box::new(SetExpr::Select(Box::new(Select {
                select_token: AttachedToken::empty(),
                optimizer_hints: vec![],
                distinct: None,
                select_modifiers: None,
                top: None,
                top_before_distinct: false,
                projection: vec![SelectItem::UnnamedExpr(Expr::Identifier(Ident {
                    value: "quoted `` identifier".into(),
                    quote_style: Some('`'),
                    span: Span::empty(),
                }))],
                exclude: None,
                into: None,
                from: vec![],
                lateral_views: vec![],
                prewhere: None,
                selection: None,
                group_by: GroupByExpr::Expressions(vec![], vec![]),
                cluster_by: vec![],
                distribute_by: vec![],
                sort_by: vec![],
                having: None,
                named_window: vec![],
                qualify: None,
                window_before_qualify: false,
                value_table_mode: None,
                connect_by: vec![],
                flavor: SelectFlavor::Standard,
            }))),
            order_by: None,
            limit_clause: None,
            fetch: None,
            locks: vec![],
            for_clause: None,
            settings: None,
            format_clause: None,
            pipe_operators: vec![],
        }))
    );
}

#[test]
fn parse_escaped_backticks_with_escape() {
    let sql = "SELECT ```quoted identifier```";
    assert_eq!(
        TestedDialects::new(vec![Box::new(MySqlDialect {})]).verified_stmt(sql),
        Statement::Query(Box::new(Query {
            with: None,
            body: Box::new(SetExpr::Select(Box::new(Select {
                select_token: AttachedToken::empty(),
                optimizer_hints: vec![],
                distinct: None,
                select_modifiers: None,
                top: None,
                top_before_distinct: false,
                projection: vec![SelectItem::UnnamedExpr(Expr::Identifier(Ident {
                    value: "`quoted identifier`".into(),
                    quote_style: Some('`'),
                    span: Span::empty(),
                }))],
                exclude: None,
                into: None,
                from: vec![],
                lateral_views: vec![],
                prewhere: None,
                selection: None,
                group_by: GroupByExpr::Expressions(vec![], vec![]),
                cluster_by: vec![],
                distribute_by: vec![],
                sort_by: vec![],
                having: None,
                named_window: vec![],
                qualify: None,
                window_before_qualify: false,
                value_table_mode: None,
                connect_by: vec![],
                flavor: SelectFlavor::Standard,
            }))),
            order_by: None,
            limit_clause: None,
            fetch: None,
            locks: vec![],
            for_clause: None,
            settings: None,
            format_clause: None,
            pipe_operators: vec![],
        }))
    );
}

#[test]
fn parse_escaped_backticks_with_no_escape() {
    let sql = "SELECT ```quoted identifier```";
    assert_eq!(
        TestedDialects::new_with_options(
            vec![Box::new(MySqlDialect {})],
            ParserOptions::new().with_unescape(false)
        )
        .verified_stmt(sql),
        Statement::Query(Box::new(Query {
            with: None,
            body: Box::new(SetExpr::Select(Box::new(Select {
                select_token: AttachedToken::empty(),
                optimizer_hints: vec![],
                distinct: None,
                select_modifiers: None,
                top: None,
                top_before_distinct: false,
                projection: vec![SelectItem::UnnamedExpr(Expr::Identifier(Ident {
                    value: "``quoted identifier``".into(),
                    quote_style: Some('`'),
                    span: Span::empty(),
                }))],
                exclude: None,
                into: None,
                from: vec![],
                lateral_views: vec![],
                prewhere: None,
                selection: None,
                group_by: GroupByExpr::Expressions(vec![], vec![]),
                cluster_by: vec![],
                distribute_by: vec![],
                sort_by: vec![],
                having: None,
                named_window: vec![],
                qualify: None,
                window_before_qualify: false,
                value_table_mode: None,
                connect_by: vec![],
                flavor: SelectFlavor::Standard,
            }))),
            order_by: None,
            limit_clause: None,
            fetch: None,
            locks: vec![],
            for_clause: None,
            settings: None,
            format_clause: None,
            pipe_operators: vec![],
        }))
    );
}

#[test]
fn parse_unterminated_escape() {
    let sql = r"SELECT 'I\'m not fine\'";
    let result = std::panic::catch_unwind(|| mysql().one_statement_parses_to(sql, ""));
    assert!(result.is_err());

    let sql = r"SELECT 'I\\'m not fine'";
    let result = std::panic::catch_unwind(|| mysql().one_statement_parses_to(sql, ""));
    assert!(result.is_err());
}

#[test]
fn check_roundtrip_of_escaped_string() {
    let options = ParserOptions::new().with_unescape(false);

    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r"SELECT 'I\'m fine'");
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT 'I''m fine'"#);
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r"SELECT 'I\\\'m fine'");
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r"SELECT 'I\\\'m fine'");
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT "I\"m fine""#);
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT "I""m fine""#);
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT "I\\\"m fine""#);
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT "I\\\"m fine""#);
    TestedDialects::new_with_options(vec![Box::new(MySqlDialect {})], options.clone())
        .verified_stmt(r#"SELECT "I'm ''fine''""#);
}

#[test]
fn parse_create_table_with_minimum_display_width() {
    let sql = "CREATE TABLE foo (bar_tinyint TINYINT(3), bar_smallint SMALLINT(5), bar_mediumint MEDIUMINT(6), bar_int INT(11), bar_bigint BIGINT(20))";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![
                    ColumnDef {
                        name: Ident::new("bar_tinyint"),
                        data_type: DataType::TinyInt(Some(3)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_smallint"),
                        data_type: DataType::SmallInt(Some(5)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_mediumint"),
                        data_type: DataType::MediumInt(Some(6)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_int"),
                        data_type: DataType::Int(Some(11)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_bigint"),
                        data_type: DataType::BigInt(Some(20)),
                        options: vec![],
                    }
                ],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_create_table_unsigned() {
    let sql = "CREATE TABLE foo (bar_tinyint TINYINT(3) UNSIGNED, bar_smallint SMALLINT(5) UNSIGNED, bar_mediumint MEDIUMINT(13) UNSIGNED, bar_int INT(11) UNSIGNED, bar_bigint BIGINT(20) UNSIGNED)";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![
                    ColumnDef {
                        name: Ident::new("bar_tinyint"),
                        data_type: DataType::TinyIntUnsigned(Some(3)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_smallint"),
                        data_type: DataType::SmallIntUnsigned(Some(5)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_mediumint"),
                        data_type: DataType::MediumIntUnsigned(Some(13)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_int"),
                        data_type: DataType::IntUnsigned(Some(11)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_bigint"),
                        data_type: DataType::BigIntUnsigned(Some(20)),
                        options: vec![],
                    },
                ],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_signed_data_types() {
    let sql = "CREATE TABLE foo (bar_tinyint TINYINT(3) SIGNED, bar_smallint SMALLINT(5) SIGNED, bar_mediumint MEDIUMINT(13) SIGNED, bar_int INT(11) SIGNED, bar_bigint BIGINT(20) SIGNED)";
    let canonical = "CREATE TABLE foo (bar_tinyint TINYINT(3), bar_smallint SMALLINT(5), bar_mediumint MEDIUMINT(13), bar_int INT(11), bar_bigint BIGINT(20))";
    match mysql().one_statement_parses_to(sql, canonical) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![
                    ColumnDef {
                        name: Ident::new("bar_tinyint"),
                        data_type: DataType::TinyInt(Some(3)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_smallint"),
                        data_type: DataType::SmallInt(Some(5)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_mediumint"),
                        data_type: DataType::MediumInt(Some(13)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_int"),
                        data_type: DataType::Int(Some(11)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_bigint"),
                        data_type: DataType::BigInt(Some(20)),
                        options: vec![],
                    },
                ],
                columns
            );
        }
        _ => unreachable!(),
    }
    all_dialects_except(|d| d.supports_data_type_signed_suffix()).one_of_identical_results(
        |dialect| {
            let error = sqlparser::parser::Parser::parse_sql(dialect, sql)
                .expect_err("SIGNED suffix should not be allowed");
            assert!(error.to_string().contains("SIGNED"), "{dialect:?}: {error}");
            // Each dialect rejects the same workload; its own delimiter
            // diagnostics need not be byte-identical to another dialect's.
            true
        },
    );
}

#[test]
fn parse_deprecated_mysql_unsigned_data_types() {
    let sql = "CREATE TABLE foo (bar_decimal DECIMAL UNSIGNED, bar_decimal_prec DECIMAL(10) UNSIGNED, bar_decimal_scale DECIMAL(10,2) UNSIGNED, bar_dec DEC UNSIGNED, bar_dec_prec DEC(10) UNSIGNED, bar_dec_scale DEC(10,2) UNSIGNED, bar_float FLOAT UNSIGNED, bar_float_prec FLOAT(10) UNSIGNED, bar_float_scale FLOAT(10,2) UNSIGNED, bar_double DOUBLE UNSIGNED, bar_double_prec DOUBLE(10) UNSIGNED, bar_double_scale DOUBLE(10,2) UNSIGNED, bar_real REAL UNSIGNED, bar_double_precision DOUBLE PRECISION UNSIGNED)";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![
                    ColumnDef {
                        name: Ident::new("bar_decimal"),
                        data_type: DataType::DecimalUnsigned(ExactNumberInfo::None),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_decimal_prec"),
                        data_type: DataType::DecimalUnsigned(ExactNumberInfo::Precision(10)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_decimal_scale"),
                        data_type: DataType::DecimalUnsigned(ExactNumberInfo::PrecisionAndScale(
                            10, 2
                        )),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_dec"),
                        data_type: DataType::DecUnsigned(ExactNumberInfo::None),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_dec_prec"),
                        data_type: DataType::DecUnsigned(ExactNumberInfo::Precision(10)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_dec_scale"),
                        data_type: DataType::DecUnsigned(ExactNumberInfo::PrecisionAndScale(10, 2)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_float"),
                        data_type: DataType::FloatUnsigned(ExactNumberInfo::None),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_float_prec"),
                        data_type: DataType::FloatUnsigned(ExactNumberInfo::Precision(10)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_float_scale"),
                        data_type: DataType::FloatUnsigned(ExactNumberInfo::PrecisionAndScale(
                            10, 2
                        )),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_double"),
                        data_type: DataType::DoubleUnsigned(ExactNumberInfo::None),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_double_prec"),
                        data_type: DataType::DoubleUnsigned(ExactNumberInfo::Precision(10)),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_double_scale"),
                        data_type: DataType::DoubleUnsigned(ExactNumberInfo::PrecisionAndScale(
                            10, 2
                        )),
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_real"),
                        data_type: DataType::RealUnsigned,
                        options: vec![],
                    },
                    ColumnDef {
                        name: Ident::new("bar_double_precision"),
                        data_type: DataType::DoublePrecisionUnsigned,
                        options: vec![],
                    },
                ],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_simple_insert() {
    let sql = r"INSERT INTO tasks (title, priority) VALUES ('Test Some Inserts', 1), ('Test Entry 2', 2), ('Test Entry 3', 3)";

    match mysql().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tasks")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("title")),
                    Expr::Identifier(Ident::new("priority"))
                ],
                columns
            );
            assert!(on.is_none());
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![
                            Parens::with_empty_span(vec![
                                Expr::Value(
                                    (Value::SingleQuotedString("Test Some Inserts".to_string()))
                                        .with_empty_span()
                                ),
                                Expr::value(number("1"))
                            ]),
                            Parens::with_empty_span(vec![
                                Expr::Value(
                                    (Value::SingleQuotedString("Test Entry 2".to_string()))
                                        .with_empty_span()
                                ),
                                Expr::value(number("2"))
                            ]),
                            Parens::with_empty_span(vec![
                                Expr::Value(
                                    (Value::SingleQuotedString("Test Entry 3".to_string()))
                                        .with_empty_span()
                                ),
                                Expr::value(number("3"))
                            ])
                        ]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_ignore_insert() {
    let sql = r"INSERT IGNORE INTO tasks (title, priority) VALUES ('Test Some Inserts', 1)";

    match mysql_and_generic().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            ignore,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tasks")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("title")),
                    Expr::Identifier(Ident::new("priority"))
                ],
                columns
            );
            assert!(on.is_none());
            assert!(ignore);
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::Value(
                                (Value::SingleQuotedString("Test Some Inserts".to_string()))
                                    .with_empty_span()
                            ),
                            Expr::value(number("1"))
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_priority_insert() {
    let sql = r"INSERT HIGH_PRIORITY INTO tasks (title, priority) VALUES ('Test Some Inserts', 1)";

    match mysql_and_generic().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            priority,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tasks")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("title")),
                    Expr::Identifier(Ident::new("priority"))
                ],
                columns
            );
            assert!(on.is_none());
            assert_eq!(priority, Some(HighPriority));
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::Value(
                                (Value::SingleQuotedString("Test Some Inserts".to_string()))
                                    .with_empty_span()
                            ),
                            Expr::value(number("1"))
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }

    let sql2 = r"INSERT LOW_PRIORITY INTO tasks (title, priority) VALUES ('Test Some Inserts', 1)";

    match mysql().verified_stmt(sql2) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            priority,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tasks")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("title")),
                    Expr::Identifier(Ident::new("priority"))
                ],
                columns
            );
            assert!(on.is_none());
            assert_eq!(priority, Some(LowPriority));
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::Value(
                                (Value::SingleQuotedString("Test Some Inserts".to_string()))
                                    .with_empty_span()
                            ),
                            Expr::value(number("1"))
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_insert_as() {
    let sql = r"INSERT INTO `table` (`date`) VALUES ('2024-01-01') AS `alias`";
    match mysql_and_generic().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            insert_alias,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::with_quote('`', "table")])),
                table_name
            );
            assert_eq!(
                vec![Expr::Identifier(Ident::with_quote('`', "date"))],
                columns
            );
            let insert_alias = insert_alias.unwrap();

            assert_eq!(
                ObjectName::from(vec![Ident::with_quote('`', "alias")]),
                insert_alias.row_alias
            );
            assert_eq!(Some(vec![]), insert_alias.col_aliases);
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![Expr::Value(
                            (Value::SingleQuotedString("2024-01-01".to_string())).with_empty_span()
                        )])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }

    let sql = r"INSERT INTO `table` (`date`) VALUES ('2024-01-01') AS `alias` ()";
    assert!(matches!(
        mysql_and_generic().parse_sql_statements(sql),
        Err(ParserError::ParserError(_))
    ));

    let sql = r"INSERT INTO `table` (`id`, `date`) VALUES (1, '2024-01-01') AS `alias` (`mek_id`, `mek_date`)";
    match mysql_and_generic().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            insert_alias,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::with_quote('`', "table")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::with_quote('`', "id")),
                    Expr::Identifier(Ident::with_quote('`', "date"))
                ],
                columns
            );
            let insert_alias = insert_alias.unwrap();
            assert_eq!(
                ObjectName::from(vec![Ident::with_quote('`', "alias")]),
                insert_alias.row_alias
            );
            assert_eq!(
                Some(vec![
                    Ident::with_quote('`', "mek_id"),
                    Ident::with_quote('`', "mek_date")
                ]),
                insert_alias.col_aliases
            );
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::value(number("1")),
                            Expr::Value(
                                (Value::SingleQuotedString("2024-01-01".to_string()))
                                    .with_empty_span()
                            )
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_replace_insert() {
    let sql = r"REPLACE DELAYED INTO tasks (title, priority) VALUES ('Test Some Inserts', 1)";
    match mysql().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            replace_into,
            priority,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tasks")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("title")),
                    Expr::Identifier(Ident::new("priority"))
                ],
                columns
            );
            assert!(on.is_none());
            assert!(replace_into);
            assert_eq!(priority, Some(Delayed));
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::Value(
                                (Value::SingleQuotedString("Test Some Inserts".to_string()))
                                    .with_empty_span()
                            ),
                            Expr::value(number("1"))
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_empty_row_insert() {
    let sql = "INSERT INTO tb () VALUES (), ()";

    match mysql().one_statement_parses_to(sql, "INSERT INTO tb VALUES (), ()") {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("tb")])),
                table_name
            );
            assert!(columns.is_empty());
            assert!(on.is_none());
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![
                            Parens::with_empty_span(vec![]),
                            Parens::with_empty_span(vec![])
                        ]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_insert_with_on_duplicate_update() {
    let sql = "INSERT INTO permission_groups (name, description, perm_create, perm_read, perm_update, perm_delete) VALUES ('accounting_manager', 'Some description about the group', true, true, true, true) ON DUPLICATE KEY UPDATE description = VALUES(description), perm_create = VALUES(perm_create), perm_read = VALUES(perm_read), perm_update = VALUES(perm_update), perm_delete = VALUES(perm_delete)";

    match mysql().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            source,
            on,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("permission_groups")])),
                table_name
            );
            assert_eq!(
                vec![
                    Expr::Identifier(Ident::new("name")),
                    Expr::Identifier(Ident::new("description")),
                    Expr::Identifier(Ident::new("perm_create")),
                    Expr::Identifier(Ident::new("perm_read")),
                    Expr::Identifier(Ident::new("perm_update")),
                    Expr::Identifier(Ident::new("perm_delete"))
                ],
                columns
            );
            assert_eq!(
                Some(Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Values(Values {
                        value_keyword: false,
                        explicit_row: false,
                        rows: vec![Parens::with_empty_span(vec![
                            Expr::Value(
                                (Value::SingleQuotedString("accounting_manager".to_string()))
                                    .with_empty_span()
                            ),
                            Expr::Value(
                                (Value::SingleQuotedString(
                                    "Some description about the group".to_string()
                                ))
                                .with_empty_span()
                            ),
                            Expr::Value((Value::Boolean(true)).with_empty_span()),
                            Expr::Value((Value::Boolean(true)).with_empty_span()),
                            Expr::Value((Value::Boolean(true)).with_empty_span()),
                            Expr::Value((Value::Boolean(true)).with_empty_span()),
                        ])]
                    })),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                })),
                source
            );
            assert_eq!(
                Some(OnInsert::DuplicateKeyUpdate(vec![
                    Assignment {
                        target: AssignmentTarget::ColumnName(ObjectName::from(vec![Ident::new(
                            "description".to_string()
                        )])),
                        value: call("VALUES", [Expr::Identifier(Ident::new("description"))]),
                    },
                    Assignment {
                        target: AssignmentTarget::ColumnName(ObjectName::from(vec![Ident::new(
                            "perm_create".to_string()
                        )])),
                        value: call("VALUES", [Expr::Identifier(Ident::new("perm_create"))]),
                    },
                    Assignment {
                        target: AssignmentTarget::ColumnName(ObjectName::from(vec![Ident::new(
                            "perm_read".to_string()
                        )])),
                        value: call("VALUES", [Expr::Identifier(Ident::new("perm_read"))]),
                    },
                    Assignment {
                        target: AssignmentTarget::ColumnName(ObjectName::from(vec![Ident::new(
                            "perm_update".to_string()
                        )])),
                        value: call("VALUES", [Expr::Identifier(Ident::new("perm_update"))]),
                    },
                    Assignment {
                        target: AssignmentTarget::ColumnName(ObjectName::from(vec![Ident::new(
                            "perm_delete".to_string()
                        )])),
                        value: call("VALUES", [Expr::Identifier(Ident::new("perm_delete"))]),
                    },
                ])),
                on
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_select_with_numeric_prefix_column_name() {
    let sql = "SELECT 123col_$@123abc FROM \"table\"";
    match mysql().verified_stmt(sql) {
        Statement::Query(q) => {
            assert_eq!(
                q.body,
                Box::new(SetExpr::Select(Box::new(Select {
                    select_token: AttachedToken::empty(),
                    optimizer_hints: vec![],
                    distinct: None,
                    select_modifiers: None,
                    top: None,
                    top_before_distinct: false,
                    projection: vec![SelectItem::UnnamedExpr(Expr::Identifier(Ident::new(
                        "123col_$@123abc"
                    )))],
                    exclude: None,
                    into: None,
                    from: vec![TableWithJoins {
                        relation: table_from_name(ObjectName::from(vec![Ident::with_quote(
                            '"', "table"
                        )])),
                        joins: vec![]
                    }],
                    lateral_views: vec![],
                    prewhere: None,
                    selection: None,
                    group_by: GroupByExpr::Expressions(vec![], vec![]),
                    cluster_by: vec![],
                    distribute_by: vec![],
                    sort_by: vec![],
                    having: None,
                    named_window: vec![],
                    qualify: None,
                    window_before_qualify: false,
                    value_table_mode: None,
                    connect_by: vec![],
                    flavor: SelectFlavor::Standard,
                })))
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_qualified_identifiers_with_numeric_prefix() {
    // Case 1: Qualified column name that starts with digits.
    match mysql().verified_stmt("SELECT t.15to29 FROM my_table AS t") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts))) => {
                    assert_eq!(&[Ident::new("t"), Ident::new("15to29")], &parts[..]);
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 2: Qualified column name that starts with digits and on its own represents a number.
    match mysql().verified_stmt("SELECT t.15e29 FROM my_table AS t") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts))) => {
                    assert_eq!(&[Ident::new("t"), Ident::new("15e29")], &parts[..]);
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 3: Unqualified, the same token is parsed as a number.
    match mysql()
        .parse_sql_statements("SELECT 15e29 FROM my_table")
        .unwrap()
        .pop()
    {
        Some(Statement::Query(q)) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::Value(ValueWithSpan { value, .. }))) => {
                    assert_eq!(&number("15e29"), value);
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 4: Quoted simple identifier.
    match mysql().verified_stmt("SELECT `15e29` FROM my_table") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::Identifier(name))) => {
                    assert_eq!(&Ident::with_quote('`', "15e29"), name);
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 5: Quoted compound identifier.
    match mysql().verified_stmt("SELECT t.`15e29` FROM my_table AS t") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts))) => {
                    assert_eq!(
                        &[Ident::new("t"), Ident::with_quote('`', "15e29")],
                        &parts[..]
                    );
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 6: Multi-level compound identifiers.
    match mysql().verified_stmt("SELECT 1db.1table.1column") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts))) => {
                    assert_eq!(
                        &[
                            Ident::new("1db"),
                            Ident::new("1table"),
                            Ident::new("1column")
                        ],
                        &parts[..]
                    );
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }

    // Case 7: Multi-level compound quoted identifiers.
    match mysql().verified_stmt("SELECT `1`.`2`.`3`") {
        Statement::Query(q) => match *q.body {
            SetExpr::Select(s) => match s.projection.last() {
                Some(SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts))) => {
                    assert_eq!(
                        &[
                            Ident::with_quote('`', "1"),
                            Ident::with_quote('`', "2"),
                            Ident::with_quote('`', "3")
                        ],
                        &parts[..]
                    );
                }
                proj => panic!("Unexpected projection: {proj:?}"),
            },
            body => panic!("Unexpected statement body: {body:?}"),
        },
        stmt => panic!("Unexpected statement: {stmt:?}"),
    }
}

// Don't run with bigdecimal as it fails like this on rust beta:
//
// 'parse_select_with_concatenation_of_exp_number_and_numeric_prefix_column'
// panicked at 'assertion failed: `(left == right)`
//
//  left: `"SELECT 123e4, 123col_$@123abc FROM \"table\""`,
//  right: `"SELECT 1230000, 123col_$@123abc FROM \"table\""`', src/test_utils.rs:114:13
#[cfg(not(feature = "bigdecimal"))]
#[test]
fn parse_select_with_concatenation_of_exp_number_and_numeric_prefix_column() {
    let sql = "SELECT 123e4, 123col_$@123abc FROM \"table\"";
    match mysql().verified_stmt(sql) {
        Statement::Query(q) => {
            assert_eq!(
                q.body,
                Box::new(SetExpr::Select(Box::new(Select {
                    select_token: AttachedToken::empty(),
                    optimizer_hints: vec![],
                    distinct: None,
                    select_modifiers: None,
                    top: None,
                    top_before_distinct: false,
                    projection: vec![
                        SelectItem::UnnamedExpr(Expr::value(number("123e4"))),
                        SelectItem::UnnamedExpr(Expr::Identifier(Ident::new("123col_$@123abc")))
                    ],
                    exclude: None,
                    into: None,
                    from: vec![TableWithJoins {
                        relation: table_from_name(ObjectName::from(vec![Ident::with_quote(
                            '"', "table"
                        )])),
                        joins: vec![]
                    }],
                    lateral_views: vec![],
                    prewhere: None,
                    selection: None,
                    group_by: GroupByExpr::Expressions(vec![], vec![]),
                    cluster_by: vec![],
                    distribute_by: vec![],
                    sort_by: vec![],
                    having: None,
                    named_window: vec![],
                    qualify: None,
                    window_before_qualify: false,
                    value_table_mode: None,
                    connect_by: vec![],
                    flavor: SelectFlavor::Standard,
                })))
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_insert_with_numeric_prefix_column_name() {
    let sql = "INSERT INTO s1.t1 (123col_$@length123) VALUES (67.654)";
    match mysql().verified_stmt(sql) {
        Statement::Insert(Insert {
            table: table_name,
            columns,
            ..
        }) => {
            assert_eq!(
                TableObject::TableName(ObjectName::from(vec![Ident::new("s1"), Ident::new("t1")])),
                table_name
            );
            assert_eq!(
                vec![Expr::Identifier(Ident::new("123col_$@length123"))],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_update_with_joins() {
    let sql = "UPDATE orders AS o JOIN customers AS c ON o.customer_id = c.id SET o.completed = true WHERE c.firstname = 'Peter'";
    match mysql().verified_stmt(sql) {
        Statement::Update(Update {
            table,
            assignments,
            from: _from,
            selection,
            returning,
            or: None,
            postgres_target_inheritance: PostgresTargetInheritance::Default,
            order_by: _,
            limit: None,
            optimizer_hints,
            low_priority: false,
            update_token: _,
            output: _,
        }) if optimizer_hints.is_empty() => {
            assert_eq!(
                TableWithJoins {
                    relation: TableFactor::Table {
                        name: ObjectName::from(vec![Ident::new("orders")]),
                        alias: table_alias(true, "o"),
                        args: None,
                        with_hints: vec![],
                        version: None,
                        partitions: vec![],
                        with_ordinality: false,
                        json_path: None,
                        sample: None,
                        index_hints: vec![],
                    },
                    joins: vec![Join {
                        postgres_using_bindings: None,
                        relation: TableFactor::Table {
                            name: ObjectName::from(vec![Ident::new("customers")]),
                            alias: table_alias(true, "c"),
                            args: None,
                            with_hints: vec![],
                            version: None,
                            partitions: vec![],
                            with_ordinality: false,
                            json_path: None,
                            sample: None,
                            index_hints: vec![],
                        },
                        global: false,
                        join_operator: JoinOperator::Join(JoinConstraint::On(Expr::BinaryOp {
                            left: Box::new(Expr::CompoundIdentifier(vec![
                                Ident::new("o"),
                                Ident::new("customer_id")
                            ])),
                            op: BinaryOperator::Eq,
                            right: Box::new(Expr::CompoundIdentifier(vec![
                                Ident::new("c"),
                                Ident::new("id")
                            ]))
                        })),
                    }]
                },
                table
            );
            assert_eq!(
                vec![Assignment {
                    target: AssignmentTarget::ColumnName(ObjectName::from(vec![
                        Ident::new("o"),
                        Ident::new("completed")
                    ])),
                    value: Expr::Value((Value::Boolean(true)).with_empty_span())
                }],
                assignments
            );
            assert_eq!(
                Some(Expr::BinaryOp {
                    left: Box::new(Expr::CompoundIdentifier(vec![
                        Ident::new("c"),
                        Ident::new("firstname")
                    ])),
                    op: BinaryOperator::Eq,
                    right: Box::new(Expr::Value(
                        (Value::SingleQuotedString("Peter".to_string())).with_empty_span()
                    ))
                }),
                selection
            );
            assert_eq!(None, returning);
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_update_with_order_by() {
    let sql = "UPDATE foo SET bar = false WHERE foo = true ORDER BY foo ASC";
    match mysql_and_generic().verified_stmt(sql) {
        Statement::Update(Update { order_by, .. }) => {
            assert_eq!(
                vec![OrderByExpr {
                    expr: Expr::Identifier(Ident {
                        value: "foo".to_owned(),
                        quote_style: None,
                        span: Span::empty(),
                    }),
                    options: OrderByOptions {
                        asc: Some(true),
                        nulls_first: None,
                    },
                    with_fill: None,
                }],
                order_by
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_update_with_order_by_and_limit() {
    let sql = "UPDATE foo SET bar = false WHERE foo = true ORDER BY foo ASC LIMIT 10";
    match mysql_and_generic().verified_stmt(sql) {
        Statement::Update(Update {
            order_by, limit, ..
        }) => {
            assert_eq!(
                vec![OrderByExpr {
                    expr: Expr::Identifier(Ident {
                        value: "foo".to_owned(),
                        quote_style: None,
                        span: Span::empty(),
                    }),
                    options: OrderByOptions {
                        asc: Some(true),
                        nulls_first: None,
                    },
                    with_fill: None,
                }],
                order_by
            );
            assert_eq!(Some(Expr::value(number("10"))), limit);
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_delete_with_order_by() {
    let sql = "DELETE FROM customers ORDER BY id DESC";
    match mysql().verified_stmt(sql) {
        Statement::Delete(Delete { order_by, .. }) => {
            assert_eq!(
                vec![OrderByExpr {
                    expr: Expr::Identifier(Ident {
                        value: "id".to_owned(),
                        quote_style: None,
                        span: Span::empty(),
                    }),
                    options: OrderByOptions {
                        asc: Some(false),
                        nulls_first: None,
                    },
                    with_fill: None,
                }],
                order_by
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_delete_with_limit() {
    let sql = "DELETE FROM customers LIMIT 100";
    match mysql().verified_stmt(sql) {
        Statement::Delete(Delete { limit, .. }) => {
            assert_eq!(Some(Expr::value(number("100"))), limit);
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_alter_table_add_column() {
    match mysql().verified_stmt("ALTER TABLE tab ADD COLUMN b INT FIRST") {
        Statement::AlterTable(AlterTable {
            name,
            if_exists,
            only,
            operations,
            table_type,
            comment: None,
            location: _,
            on_cluster: _,
            end_token: _,
        }) => {
            assert_eq!(name.to_string(), "tab");
            assert!(!if_exists);
            assert_eq!(table_type, None);
            assert!(!only);
            assert_eq!(
                operations,
                vec![AlterTableOperation::AddColumn {
                    column_keyword: true,
                    if_not_exists: false,
                    column_def: ColumnDef {
                        name: "b".into(),
                        data_type: DataType::Int(None),
                        options: vec![],
                    },
                    column_position: Some(MySQLColumnPosition::First),
                },]
            );
        }
        _ => unreachable!(),
    }

    match mysql().verified_stmt("ALTER TABLE tab ADD COLUMN b INT AFTER foo") {
        Statement::AlterTable(AlterTable {
            name,
            if_exists,
            only,
            operations,
            ..
        }) => {
            assert_eq!(name.to_string(), "tab");
            assert!(!if_exists);
            assert!(!only);
            assert_eq!(
                operations,
                vec![AlterTableOperation::AddColumn {
                    column_keyword: true,
                    if_not_exists: false,
                    column_def: ColumnDef {
                        name: "b".into(),
                        data_type: DataType::Int(None),
                        options: vec![],
                    },
                    column_position: Some(MySQLColumnPosition::After(Ident {
                        value: String::from("foo"),
                        quote_style: None,
                        span: Span::empty(),
                    })),
                },]
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_alter_table_add_columns() {
    match mysql()
        .verified_stmt("ALTER TABLE tab ADD COLUMN a TEXT FIRST, ADD COLUMN b INT AFTER foo")
    {
        Statement::AlterTable(AlterTable {
            name,
            if_exists,
            only,
            operations,
            ..
        }) => {
            assert_eq!(name.to_string(), "tab");
            assert!(!if_exists);
            assert!(!only);
            assert_eq!(
                operations,
                vec![
                    AlterTableOperation::AddColumn {
                        column_keyword: true,
                        if_not_exists: false,
                        column_def: ColumnDef {
                            name: "a".into(),
                            data_type: DataType::Text,
                            options: vec![],
                        },
                        column_position: Some(MySQLColumnPosition::First),
                    },
                    AlterTableOperation::AddColumn {
                        column_keyword: true,
                        if_not_exists: false,
                        column_def: ColumnDef {
                            name: "b".into(),
                            data_type: DataType::Int(None),
                            options: vec![],
                        },
                        column_position: Some(MySQLColumnPosition::After(Ident {
                            value: String::from("foo"),
                            quote_style: None,
                            span: Span::empty(),
                        })),
                    },
                ]
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_alter_table_drop_primary_key() {
    assert_matches!(
        alter_table_op(mysql_and_generic().verified_stmt("ALTER TABLE tab DROP PRIMARY KEY")),
        AlterTableOperation::DropPrimaryKey {
            drop_behavior: None
        }
    );
}

#[test]
fn parse_alter_table_drop_foreign_key() {
    assert_matches!(
        alter_table_op(
            mysql_and_generic().verified_stmt("ALTER TABLE tab DROP FOREIGN KEY foo_ibfk_1")
        ),
        AlterTableOperation::DropForeignKey { name, .. } if name.value == "foo_ibfk_1"
    );
}

#[test]
fn parse_alter_table_change_column() {
    let expected_name = ObjectName::from(vec![Ident::new("orders")]);
    let expected_operation = AlterTableOperation::ChangeColumn {
        old_name: Ident::new("description"),
        new_name: Ident::new("desc"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: None,
    };

    let sql1 = "ALTER TABLE orders CHANGE COLUMN description desc TEXT NOT NULL";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation, operation);

    let sql2 = "ALTER TABLE orders CHANGE description desc TEXT NOT NULL";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation, operation);

    let expected_operation = AlterTableOperation::ChangeColumn {
        old_name: Ident::new("description"),
        new_name: Ident::new("desc"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::First),
    };
    let sql3 = "ALTER TABLE orders CHANGE COLUMN description desc TEXT NOT NULL FIRST";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql3), &expected_name.to_string());
    assert_eq!(expected_operation, operation);

    let expected_operation = AlterTableOperation::ChangeColumn {
        old_name: Ident::new("description"),
        new_name: Ident::new("desc"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::After(Ident {
            value: String::from("foo"),
            quote_style: None,
            span: Span::empty(),
        })),
    };
    let sql4 = "ALTER TABLE orders CHANGE COLUMN description desc TEXT NOT NULL AFTER foo";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql4), &expected_name.to_string());
    assert_eq!(expected_operation, operation);
}

#[test]
fn parse_alter_table_change_column_with_column_position() {
    let expected_name = ObjectName::from(vec![Ident::new("orders")]);
    let expected_operation_first = AlterTableOperation::ChangeColumn {
        old_name: Ident::new("description"),
        new_name: Ident::new("desc"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::First),
    };

    let sql1 = "ALTER TABLE orders CHANGE COLUMN description desc TEXT NOT NULL FIRST";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation_first, operation);

    let sql2 = "ALTER TABLE orders CHANGE description desc TEXT NOT NULL FIRST";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation_first, operation);

    let expected_operation_after = AlterTableOperation::ChangeColumn {
        old_name: Ident::new("description"),
        new_name: Ident::new("desc"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::After(Ident {
            value: String::from("total_count"),
            quote_style: None,
            span: Span::empty(),
        })),
    };

    let sql1 = "ALTER TABLE orders CHANGE COLUMN description desc TEXT NOT NULL AFTER total_count";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation_after, operation);

    let sql2 = "ALTER TABLE orders CHANGE description desc TEXT NOT NULL AFTER total_count";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation_after, operation);
}

#[test]
fn parse_alter_table_modify_column() {
    let expected_name = ObjectName::from(vec![Ident::new("orders")]);
    let expected_operation = AlterTableOperation::ModifyColumn {
        col_name: Ident::new("description"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: None,
    };

    let sql1 = "ALTER TABLE orders MODIFY COLUMN description TEXT NOT NULL";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation, operation);

    let sql2 = "ALTER TABLE orders MODIFY description TEXT NOT NULL";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation, operation);

    let expected_operation = AlterTableOperation::ModifyColumn {
        col_name: Ident::new("description"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::First),
    };
    let sql3 = "ALTER TABLE orders MODIFY COLUMN description TEXT NOT NULL FIRST";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql3), &expected_name.to_string());
    assert_eq!(expected_operation, operation);

    let expected_operation = AlterTableOperation::ModifyColumn {
        col_name: Ident::new("description"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::After(Ident {
            value: String::from("foo"),
            quote_style: None,
            span: Span::empty(),
        })),
    };
    let sql4 = "ALTER TABLE orders MODIFY COLUMN description TEXT NOT NULL AFTER foo";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql4), &expected_name.to_string());
    assert_eq!(expected_operation, operation);
}

#[test]
fn parse_alter_table_with_algorithm() {
    let sql = "ALTER TABLE tab ALGORITHM = COPY";
    let expected_operation = AlterTableOperation::Algorithm {
        equals: true,
        algorithm: AlterTableAlgorithm::Copy,
    };
    let operation = alter_table_op(mysql_and_generic().verified_stmt(sql));
    assert_eq!(expected_operation, operation);

    //  Check order doesn't matter
    let sql = "ALTER TABLE users DROP COLUMN password_digest, ALGORITHM = COPY, RENAME COLUMN name TO username";
    let stmt = mysql_and_generic().verified_stmt(sql);
    match stmt {
        Statement::AlterTable(AlterTable { operations, .. }) => {
            assert_eq!(
                operations,
                vec![
                    AlterTableOperation::DropColumn {
                        has_column_keyword: true,
                        column_names: vec![Ident::new("password_digest")],
                        if_exists: false,
                        drop_behavior: None,
                    },
                    AlterTableOperation::Algorithm {
                        equals: true,
                        algorithm: AlterTableAlgorithm::Copy,
                    },
                    AlterTableOperation::RenameColumn {
                        old_column_name: Ident::new("name"),
                        new_column_name: Ident::new("username")
                    },
                ]
            )
        }
        _ => panic!("Unexpected statement {stmt}"),
    }

    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM DEFAULT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM INSTANT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM INPLACE");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM COPY");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM = DEFAULT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM = INSTANT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM = INPLACE");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` ALGORITHM = COPY");
}

#[test]
fn parse_alter_table_with_lock() {
    let sql = "ALTER TABLE tab LOCK = SHARED";
    let expected_operation = AlterTableOperation::Lock {
        equals: true,
        lock: AlterTableLock::Shared,
    };
    let operation = alter_table_op(mysql_and_generic().verified_stmt(sql));
    assert_eq!(expected_operation, operation);

    let sql = "ALTER TABLE users DROP COLUMN password_digest, LOCK = EXCLUSIVE, RENAME COLUMN name TO username";
    let stmt = mysql_and_generic().verified_stmt(sql);
    match stmt {
        Statement::AlterTable(AlterTable { operations, .. }) => {
            assert_eq!(
                operations,
                vec![
                    AlterTableOperation::DropColumn {
                        has_column_keyword: true,
                        column_names: vec![Ident::new("password_digest")],
                        if_exists: false,
                        drop_behavior: None,
                    },
                    AlterTableOperation::Lock {
                        equals: true,
                        lock: AlterTableLock::Exclusive,
                    },
                    AlterTableOperation::RenameColumn {
                        old_column_name: Ident::new("name"),
                        new_column_name: Ident::new("username")
                    },
                ]
            )
        }
        _ => panic!("Unexpected statement {stmt}"),
    }
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK DEFAULT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK SHARED");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK NONE");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK EXCLUSIVE");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK = DEFAULT");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK = SHARED");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK = NONE");
    mysql_and_generic().verified_stmt("ALTER TABLE `users` LOCK = EXCLUSIVE");
}

#[test]
fn parse_alter_table_auto_increment() {
    let sql = "ALTER TABLE tab AUTO_INCREMENT = 42";
    let expected_operation = AlterTableOperation::AutoIncrement {
        equals: true,
        value: number("42").with_empty_span(),
    };
    let operation = alter_table_op(mysql().verified_stmt(sql));
    assert_eq!(expected_operation, operation);

    mysql_and_generic().verified_stmt("ALTER TABLE `users` AUTO_INCREMENT 42");
}

#[test]
fn parse_alter_table_modify_column_with_column_position() {
    let expected_name = ObjectName::from(vec![Ident::new("orders")]);
    let expected_operation_first = AlterTableOperation::ModifyColumn {
        col_name: Ident::new("description"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::First),
    };

    let sql1 = "ALTER TABLE orders MODIFY COLUMN description TEXT NOT NULL FIRST";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation_first, operation);

    let sql2 = "ALTER TABLE orders MODIFY description TEXT NOT NULL FIRST";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation_first, operation);

    let expected_operation_after = AlterTableOperation::ModifyColumn {
        col_name: Ident::new("description"),
        data_type: DataType::Text,
        options: vec![ColumnOption::NotNull],
        column_position: Some(MySQLColumnPosition::After(Ident {
            value: String::from("total_count"),
            quote_style: None,
            span: Span::empty(),
        })),
    };

    let sql1 = "ALTER TABLE orders MODIFY COLUMN description TEXT NOT NULL AFTER total_count";
    let operation =
        alter_table_op_with_name(mysql().verified_stmt(sql1), &expected_name.to_string());
    assert_eq!(expected_operation_after, operation);

    let sql2 = "ALTER TABLE orders MODIFY description TEXT NOT NULL AFTER total_count";
    let operation = alter_table_op_with_name(
        mysql().one_statement_parses_to(sql2, sql1),
        &expected_name.to_string(),
    );
    assert_eq!(expected_operation_after, operation);
}

#[test]
fn parse_substring_in_select() {
    use sqlparser::tokenizer::Span;

    let sql = "SELECT DISTINCT SUBSTRING(description, 0, 1) FROM test";
    match mysql().one_statement_parses_to(
        sql,
        "SELECT DISTINCT SUBSTRING(description, 0, 1) FROM test",
    ) {
        Statement::Query(query) => {
            assert_eq!(
                Box::new(Query {
                    with: None,
                    body: Box::new(SetExpr::Select(Box::new(Select {
                        select_token: AttachedToken::empty(),
                        optimizer_hints: vec![],
                        distinct: Some(Distinct::Distinct),
                        select_modifiers: None,
                        top: None,
                        top_before_distinct: false,
                        projection: vec![SelectItem::UnnamedExpr(Expr::Substring {
                            expr: Box::new(Expr::Identifier(Ident {
                                value: "description".to_string(),
                                quote_style: None,
                                span: Span::empty(),
                            })),
                            substring_from: Some(Box::new(Expr::Value(
                                (number("0")).with_empty_span()
                            ))),
                            substring_for: Some(Box::new(Expr::Value(
                                (number("1")).with_empty_span()
                            ))),
                            special: true,
                            shorthand: false,
                        })],
                        exclude: None,
                        into: None,
                        from: vec![TableWithJoins {
                            relation: table_from_name(ObjectName::from(vec![Ident {
                                value: "test".to_string(),
                                quote_style: None,
                                span: Span::empty(),
                            }])),
                            joins: vec![]
                        }],
                        lateral_views: vec![],
                        prewhere: None,
                        selection: None,
                        group_by: GroupByExpr::Expressions(vec![], vec![]),
                        cluster_by: vec![],
                        distribute_by: vec![],
                        sort_by: vec![],
                        having: None,
                        named_window: vec![],
                        window_before_qualify: false,
                        qualify: None,
                        value_table_mode: None,
                        connect_by: vec![],
                        flavor: SelectFlavor::Standard,
                    }))),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                }),
                query
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_show_variables() {
    mysql_and_generic().verified_stmt("SHOW VARIABLES");
    mysql_and_generic().verified_stmt("SHOW VARIABLES LIKE 'admin%'");
    mysql_and_generic().verified_stmt("SHOW VARIABLES WHERE value = '3306'");
    mysql_and_generic().verified_stmt("SHOW GLOBAL VARIABLES");
    mysql_and_generic().verified_stmt("SHOW GLOBAL VARIABLES LIKE 'admin%'");
    mysql_and_generic().verified_stmt("SHOW GLOBAL VARIABLES WHERE value = '3306'");
    mysql_and_generic().verified_stmt("SHOW SESSION VARIABLES");
    mysql_and_generic().verified_stmt("SHOW SESSION VARIABLES LIKE 'admin%'");
    mysql_and_generic().verified_stmt("SHOW GLOBAL VARIABLES WHERE value = '3306'");
}

#[test]
fn parse_rlike_and_regexp() {
    for s in &[
        "SELECT 1 WHERE 'a' RLIKE '^a$'",
        "SELECT 1 WHERE 'a' REGEXP '^a$'",
        "SELECT 1 WHERE 'a' NOT RLIKE '^a$'",
        "SELECT 1 WHERE 'a' NOT REGEXP '^a$'",
    ] {
        mysql_and_generic().verified_only_select(s);
    }
}

#[test]
fn parse_like_with_escape() {
    // verify backslash is not stripped for escaped wildcards
    mysql().verified_only_select(r#"SELECT 'a\%c' LIKE 'a\%c'"#);
    mysql().verified_only_select(r#"SELECT 'a\_c' LIKE 'a\_c'"#);
    mysql().verified_only_select(r#"SELECT '%\_\%' LIKE '%\_\%'"#);
    mysql().verified_only_select(r#"SELECT '\_\%' LIKE CONCAT('\_', '\%')"#);
    mysql().verified_only_select(r#"SELECT 'a%c' LIKE 'a$%c' ESCAPE '$'"#);
    mysql().verified_only_select(r#"SELECT 'a_c' LIKE 'a#_c' ESCAPE '#'"#);
}

#[test]
fn parse_kill() {
    let stmt = mysql_and_generic().verified_stmt("KILL CONNECTION 5");
    assert_eq!(
        stmt,
        Statement::Kill {
            modifier: Some(KillType::Connection),
            id: 5,
        }
    );

    let stmt = mysql_and_generic().verified_stmt("KILL QUERY 5");
    assert_eq!(
        stmt,
        Statement::Kill {
            modifier: Some(KillType::Query),
            id: 5,
        }
    );

    let stmt = mysql_and_generic().verified_stmt("KILL 5");
    assert_eq!(
        stmt,
        Statement::Kill {
            modifier: None,
            id: 5,
        }
    );
}

#[test]
fn parse_table_column_option_on_update() {
    let sql1 = "CREATE TABLE foo (`modification_time` DATETIME ON UPDATE CURRENT_TIMESTAMP())";
    match mysql().verified_stmt(sql1) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "foo");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::with_quote('`', "modification_time"),
                    data_type: DataType::Datetime(None),
                    options: vec![ColumnOptionDef {
                        name: None,
                        option: ColumnOption::OnUpdate(call("CURRENT_TIMESTAMP", [])),
                    },],
                }],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_set_names() {
    let stmt = mysql_and_generic().verified_stmt("SET NAMES utf8mb4");
    assert_eq!(
        stmt,
        Statement::Set(Set::SetNames {
            charset_name: "utf8mb4".into(),
            collation_name: None,
        })
    );

    let stmt = mysql_and_generic().verified_stmt("SET NAMES utf8mb4 COLLATE bogus");
    assert_eq!(
        stmt,
        Statement::Set(Set::SetNames {
            charset_name: "utf8mb4".into(),
            collation_name: Some("bogus".to_string()),
        })
    );

    let stmt = mysql_and_generic()
        .parse_sql_statements("set names utf8mb4 collate bogus")
        .unwrap();
    assert_eq!(
        stmt,
        vec![Statement::Set(Set::SetNames {
            charset_name: "utf8mb4".into(),
            collation_name: Some("bogus".to_string()),
        })]
    );

    let stmt = mysql_and_generic().verified_stmt("SET NAMES DEFAULT");
    assert_eq!(stmt, Statement::Set(Set::SetNamesDefault {}));
}

#[test]
fn parse_limit_my_sql_syntax() {
    mysql_and_generic().verified_stmt("SELECT id, fname, lname FROM customer LIMIT 10 OFFSET 5");
    mysql_and_generic().verified_stmt("SELECT id, fname, lname FROM customer LIMIT 5, 10");
    mysql_and_generic().verified_stmt("SELECT * FROM user LIMIT ? OFFSET ?");
}

#[test]
fn parse_create_table_with_index_definition() {
    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, INDEX (id))",
        "CREATE TABLE tb (id INT, INDEX (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, index USING BTREE (id))",
        "CREATE TABLE tb (id INT, INDEX USING BTREE (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, KEY USING HASH (id))",
        "CREATE TABLE tb (id INT, KEY USING HASH (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, key index (id))",
        "CREATE TABLE tb (id INT, KEY index (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, INDEX 'index' (id))",
        "CREATE TABLE tb (id INT, INDEX 'index' (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, INDEX index USING BTREE (id))",
        "CREATE TABLE tb (id INT, INDEX index USING BTREE (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, INDEX index USING HASH (id))",
        "CREATE TABLE tb (id INT, INDEX index USING HASH (id))",
    );

    mysql_and_generic().one_statement_parses_to(
        "CREATE TABLE tb (id INT, INDEX (c1, c2, c3, c4,c5))",
        "CREATE TABLE tb (id INT, INDEX (c1, c2, c3, c4, c5))",
    );
}

#[test]
fn parse_create_table_unallow_constraint_then_index() {
    let sql = "CREATE TABLE foo (bar INT, CONSTRAINT constr INDEX index (bar))";
    assert!(mysql_and_generic().parse_sql_statements(sql).is_err());

    let sql = "CREATE TABLE foo (bar INT, INDEX index (bar))";
    assert!(mysql_and_generic().parse_sql_statements(sql).is_ok());
}

#[test]
fn parse_create_table_constraint_check_without_name() {
    let dialects = all_dialects_where(|d| d.supports_constraint_keyword_without_name());
    dialects.one_statement_parses_to(
        "CREATE TABLE t (x INT, CONSTRAINT PRIMARY KEY (x))",
        "CREATE TABLE t (x INT, PRIMARY KEY (x))",
    );
    dialects.one_statement_parses_to(
        "CREATE TABLE t (x INT, CONSTRAINT UNIQUE (x))",
        "CREATE TABLE t (x INT, UNIQUE (x))",
    );
    dialects.one_statement_parses_to(
        "CREATE TABLE t (x INT, CONSTRAINT FOREIGN KEY (x) REFERENCES t2(id))",
        "CREATE TABLE t (x INT, FOREIGN KEY (x) REFERENCES t2(id))",
    );
    dialects.one_statement_parses_to(
        "CREATE TABLE t (x INT, CONSTRAINT CHECK (x > 1))",
        "CREATE TABLE t (x INT, CHECK (x > 1))",
    );
}

#[test]
fn parse_create_table_with_fulltext_definition() {
    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT INDEX (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT KEY (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT potato (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT INDEX potato (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, FULLTEXT KEY potato (id))");

    mysql_and_generic()
        .verified_stmt("CREATE TABLE tb (c1 INT, c2 INT, FULLTEXT KEY potato (c1, c2))");
}

#[test]
fn parse_create_table_with_spatial_definition() {
    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL INDEX (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL KEY (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL potato (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL INDEX potato (id))");

    mysql_and_generic().verified_stmt("CREATE TABLE tb (id INT, SPATIAL KEY potato (id))");

    mysql_and_generic()
        .verified_stmt("CREATE TABLE tb (c1 INT, c2 INT, SPATIAL KEY potato (c1, c2))");
}

#[test]
fn parse_fulltext_expression() {
    mysql_and_generic().verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST ('string')");

    mysql_and_generic().verified_stmt(
        "SELECT * FROM tb WHERE MATCH (c1) AGAINST ('string' IN NATURAL LANGUAGE MODE)",
    );

    mysql_and_generic().verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST ('string' IN NATURAL LANGUAGE MODE WITH QUERY EXPANSION)");

    mysql_and_generic()
        .verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST ('string' IN BOOLEAN MODE)");

    mysql_and_generic()
        .verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST ('string' WITH QUERY EXPANSION)");

    mysql_and_generic()
        .verified_stmt("SELECT * FROM tb WHERE MATCH (c1, c2, c3) AGAINST ('string')");

    mysql_and_generic().verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST (123)");

    mysql_and_generic().verified_stmt("SELECT * FROM tb WHERE MATCH (c1) AGAINST (NULL)");

    mysql_and_generic().verified_stmt("SELECT COUNT(IF(MATCH (title, body) AGAINST ('database' IN NATURAL LANGUAGE MODE), 1, NULL)) AS count FROM articles");
}

#[test]
#[should_panic = "Expected: FULLTEXT or SPATIAL option without constraint name, found: cons"]
fn parse_create_table_with_fulltext_definition_should_not_accept_constraint_name() {
    mysql_and_generic().verified_stmt("CREATE TABLE tb (c1 INT, CONSTRAINT cons FULLTEXT (c1))");
}

#[test]
fn parse_values() {
    mysql().verified_stmt("VALUES ROW(1, true, 'a')");
    mysql().verified_stmt("SELECT a, c FROM (VALUES ROW(1, true, 'a'), ROW(2, false, 'b'), ROW(3, false, 'c')) AS t (a, b, c)");
}

#[test]
fn parse_hex_string_introducer() {
    assert_eq!(
        mysql().verified_stmt("SELECT _latin1 X'4D7953514C'"),
        Statement::Query(Box::new(Query {
            with: None,
            body: Box::new(SetExpr::Select(Box::new(Select {
                select_token: AttachedToken::empty(),
                optimizer_hints: vec![],
                distinct: None,
                select_modifiers: None,
                top: None,
                top_before_distinct: false,
                projection: vec![SelectItem::UnnamedExpr(Expr::Prefixed {
                    prefix: Ident::from("_latin1"),
                    value: Expr::Value(
                        Value::HexStringLiteral("4D7953514C".to_string()).with_empty_span()
                    )
                    .into(),
                })],
                exclude: None,
                from: vec![],
                lateral_views: vec![],
                prewhere: None,
                selection: None,
                group_by: GroupByExpr::Expressions(vec![], vec![]),
                cluster_by: vec![],
                distribute_by: vec![],
                sort_by: vec![],
                having: None,
                named_window: vec![],
                window_before_qualify: false,
                qualify: None,
                value_table_mode: None,
                into: None,
                connect_by: vec![],
                flavor: SelectFlavor::Standard,
            }))),
            order_by: None,
            limit_clause: None,
            fetch: None,
            locks: vec![],
            for_clause: None,
            settings: None,
            format_clause: None,
            pipe_operators: vec![],
        }))
    )
}

#[test]
fn parse_string_introducers() {
    mysql().verified_stmt("SELECT _binary 'abc'");
    mysql().one_statement_parses_to("SELECT _utf8'abc'", "SELECT _utf8 'abc'");
    mysql().one_statement_parses_to("SELECT _utf8mb4'abc'", "SELECT _utf8mb4 'abc'");
    mysql().verified_stmt("SELECT _binary 'abc', _utf8mb4 'abc'");
}

#[test]
fn parse_div_infix() {
    mysql().verified_stmt(r#"SELECT 5 DIV 2"#);
}

#[test]
fn parse_div_infix_propagates_parse_error() {
    let err = mysql()
        .parse_sql_statements("SELECT 5 DIV")
        .expect_err("expected an error");
    assert_matches!(err, ParserError::ParserError(_));
}

#[test]
fn parse_drop_temporary_table() {
    let sql = "DROP TEMPORARY TABLE foo";
    match mysql().verified_stmt(sql) {
        Statement::Drop {
            object_type,
            if_exists,
            names,
            cascade,
            purge: _,
            temporary,
            ..
        } => {
            assert!(!if_exists);
            assert_eq!(ObjectType::Table, object_type);
            assert_eq!(
                vec!["foo"],
                names.iter().map(ToString::to_string).collect::<Vec<_>>()
            );
            assert!(!cascade);
            assert!(temporary);
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_convert_using() {
    // https://dev.mysql.com/doc/refman/8.0/en/cast-functions.html#function_convert

    // CONVERT(expr USING transcoding_name)
    mysql().verified_only_select("SELECT CONVERT('x' USING latin1)");
    mysql().verified_only_select("SELECT CONVERT(my_column USING utf8mb4) FROM my_table");

    // CONVERT(expr, type)
    mysql().verified_only_select("SELECT CONVERT('abc', CHAR(60))");
    mysql().verified_only_select("SELECT CONVERT(123.456, DECIMAL(5,2))");
    // with a type + a charset
    mysql().verified_only_select("SELECT CONVERT('test', CHAR CHARACTER SET utf8mb4)");
}

#[test]
fn parse_create_table_with_column_collate() {
    let sql = "CREATE TABLE tb (id TEXT CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci)";
    match mysql().verified_stmt(sql) {
        Statement::CreateTable(CreateTable { name, columns, .. }) => {
            assert_eq!(name.to_string(), "tb");
            assert_eq!(
                vec![ColumnDef {
                    name: Ident::new("id"),
                    data_type: DataType::Text,
                    options: vec![
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::CharacterSet(ObjectName::from(vec![Ident::new(
                                "utf8mb4"
                            )]))
                        },
                        ColumnOptionDef {
                            name: None,
                            option: ColumnOption::Collation(ObjectName::from(vec![Ident::new(
                                "utf8mb4_0900_ai_ci"
                            )]))
                        }
                    ],
                },],
                columns
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_lock_tables() {
    mysql().one_statement_parses_to(
        "LOCK TABLES trans t READ, customer WRITE",
        "LOCK TABLES trans AS t READ, customer WRITE",
    );
    mysql().verified_stmt("LOCK TABLES trans AS t READ, customer WRITE");
    mysql().verified_stmt("LOCK TABLES trans AS t READ LOCAL, customer WRITE");
    mysql().verified_stmt("LOCK TABLES trans AS t READ, customer LOW_PRIORITY WRITE");
    mysql().verified_stmt("UNLOCK TABLES");
}

#[test]
fn parse_json_table() {
    mysql().verified_only_select("SELECT * FROM JSON_TABLE('[[1, 2], [3, 4]]', '$[*]' COLUMNS(a INT PATH '$[0]', b INT PATH '$[1]')) AS t");
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE('["x", "y"]', '$[*]' COLUMNS(a VARCHAR(20) PATH '$')) AS t"#,
    );
    // with a bound parameter
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE(?, '$[*]' COLUMNS(a VARCHAR(20) PATH '$')) AS t"#,
    );
    // quote escaping
    mysql().verified_only_select(r#"SELECT * FROM JSON_TABLE('{"''": [1,2,3]}', '$."''"[*]' COLUMNS(a VARCHAR(20) PATH '$')) AS t"#);
    // double quotes
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE("[]", "$[*]" COLUMNS(a VARCHAR(20) PATH "$")) AS t"#,
    );
    // exists
    mysql().verified_only_select(r#"SELECT * FROM JSON_TABLE('[{}, {"x":1}]', '$[*]' COLUMNS(x INT EXISTS PATH '$.x')) AS t"#);
    // error handling
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE('[1,2]', '$[*]' COLUMNS(x INT PATH '$' ERROR ON ERROR)) AS t"#,
    );
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE('[1,2]', '$[*]' COLUMNS(x INT PATH '$' ERROR ON EMPTY)) AS t"#,
    );
    mysql().verified_only_select(r#"SELECT * FROM JSON_TABLE('[1,2]', '$[*]' COLUMNS(x INT PATH '$' ERROR ON EMPTY DEFAULT '0' ON ERROR)) AS t"#);
    mysql().verified_only_select(
        r#"SELECT jt.* FROM JSON_TABLE('["Alice", "Bob", "Charlie"]', '$[*]' COLUMNS(row_num FOR ORDINALITY, name VARCHAR(50) PATH '$')) AS jt"#,
    );
    mysql().verified_only_select(
        r#"SELECT * FROM JSON_TABLE('[ {"a": 1, "b": [11,111]}, {"a": 2, "b": [22,222]}, {"a":3}]', '$[*]' COLUMNS(a INT PATH '$.a', NESTED PATH '$.b[*]' COLUMNS (b INT PATH '$'))) AS jt"#,
    );
    assert_eq!(
        mysql()
            .verified_only_select(
                r#"SELECT * FROM JSON_TABLE('[1,2]', '$[*]' COLUMNS(x INT PATH '$' DEFAULT '0' ON EMPTY NULL ON ERROR)) AS t"#
            )
            .from[0]
            .relation,
        TableFactor::JsonTable {
            json_expr: Expr::Value((Value::SingleQuotedString("[1,2]".to_string())).with_empty_span()),
            json_path: Expr::Value(Value::SingleQuotedString("$[*]".to_string()).with_empty_span()),
            columns: vec![
                JsonTableColumn::Named(JsonTableNamedColumn {
                    name: Ident::new("x"),
                    r#type: DataType::Int(None),
                    character_set: None,
                    collation: None,
                    path: Expr::Value(Value::SingleQuotedString("$".to_string()).with_empty_span()),
                    exists: false,
                    on_empty: Some(JsonTableColumnErrorHandling::Default(Expr::Value(Value::SingleQuotedString("0".to_string()).with_empty_span()))),
                    on_error: Some(JsonTableColumnErrorHandling::Null),
                    on_error_before_empty: false,
                }),
            ],
            alias: table_alias(true, "t"),
        }
    );
}

#[test]
fn test_group_concat() {
    // examples taken from mysql docs
    // https://dev.mysql.com/doc/refman/8.0/en/aggregate-functions.html#function_group-concat
    mysql_and_generic().verified_expr("GROUP_CONCAT(DISTINCT test_score)");
    mysql_and_generic().verified_expr("GROUP_CONCAT(test_score ORDER BY test_score)");
    mysql_and_generic().verified_expr("GROUP_CONCAT(test_score SEPARATOR ' ')");
    mysql_and_generic()
        .verified_expr("GROUP_CONCAT(DISTINCT test_score ORDER BY test_score DESC SEPARATOR ' ')");
}

/// The XOR binary operator is only supported in MySQL
#[test]
fn parse_logical_xor() {
    let sql = "SELECT true XOR true, false XOR false, true XOR false, false XOR true";
    let select = mysql_and_generic().verified_only_select(sql);
    assert_eq!(
        SelectItem::UnnamedExpr(Expr::BinaryOp {
            left: Box::new(Expr::Value((Value::Boolean(true)).with_empty_span())),
            op: BinaryOperator::Xor,
            right: Box::new(Expr::Value((Value::Boolean(true)).with_empty_span())),
        }),
        select.projection[0]
    );
    assert_eq!(
        SelectItem::UnnamedExpr(Expr::BinaryOp {
            left: Box::new(Expr::Value((Value::Boolean(false)).with_empty_span())),
            op: BinaryOperator::Xor,
            right: Box::new(Expr::Value((Value::Boolean(false)).with_empty_span())),
        }),
        select.projection[1]
    );
    assert_eq!(
        SelectItem::UnnamedExpr(Expr::BinaryOp {
            left: Box::new(Expr::Value((Value::Boolean(true)).with_empty_span())),
            op: BinaryOperator::Xor,
            right: Box::new(Expr::Value((Value::Boolean(false)).with_empty_span())),
        }),
        select.projection[2]
    );
    assert_eq!(
        SelectItem::UnnamedExpr(Expr::BinaryOp {
            left: Box::new(Expr::Value((Value::Boolean(false)).with_empty_span())),
            op: BinaryOperator::Xor,
            right: Box::new(Expr::Value((Value::Boolean(true)).with_empty_span())),
        }),
        select.projection[3]
    );
}

#[test]
fn parse_bitstring_literal() {
    let select = mysql().verified_only_select_with_canonical("SELECT B'111'", "SELECT X'07'");
    assert_eq!(
        select.projection,
        vec![SelectItem::UnnamedExpr(Expr::Value(
            Value::HexStringLiteral("07".to_string()).with_empty_span()
        ))]
    );
    // Generic byte strings are a distinct dialect value, not MySQL BIT bytes.
    let select = TestedDialects::new(vec![Box::new(GenericDialect {})])
        .verified_only_select("SELECT B'111'");
    assert_eq!(
        select.projection,
        vec![SelectItem::UnnamedExpr(Expr::Value(
            (Value::SingleQuotedByteStringLiteral("111".to_string())).with_empty_span()
        ))]
    );
    let stmt = mysql().one_statement_parses_to("SELECT B'111'", "SELECT X'07'");
    let Statement::Query(query) = stmt else {
        panic!("expected query")
    };
    let select = query.body.as_select().unwrap();
    assert_eq!(
        select.projection,
        vec![SelectItem::UnnamedExpr(Expr::value(
            Value::HexStringLiteral("07".into())
        ))]
    );
}

#[test]
fn parse_grant() {
    let sql = "GRANT ALL ON *.* TO 'jeffrey'@'%'";
    let stmt = mysql().verified_stmt(sql);
    if let Statement::Grant(Grant {
        privileges,
        objects,
        grantees,
        with_grant_option,
        as_grantor: _,
        granted_by,
        current_grants: _,
    }) = stmt
    {
        assert_eq!(
            privileges,
            Privileges::All {
                with_privileges_keyword: false
            }
        );
        assert_eq!(
            objects,
            Some(GrantObjects::Tables(vec![ObjectName::from(vec![
                "*".into(),
                "*".into()
            ])]))
        );
        assert!(!with_grant_option);
        assert!(granted_by.is_none());
        if let [Grantee {
            grantee_type: GranteesType::None,
            name: Some(GranteeName::UserHost { user, host }),
        }] = grantees.as_slice()
        {
            assert_eq!(user.value, "jeffrey");
            assert_eq!(user.quote_style, Some('\''));
            assert_eq!(host.value, "%");
            assert_eq!(host.quote_style, Some('\''));
        } else {
            unreachable!()
        }
    } else {
        unreachable!()
    }
}

#[test]
fn parse_revoke() {
    let sql = "REVOKE ALL ON db1.* FROM 'jeffrey'@'%'";
    let stmt = mysql_and_generic().verified_stmt(sql);
    if let Statement::Revoke(Revoke {
        privileges,
        objects,
        grantees,
        granted_by,
        cascade,
        revoke_all_grant_option: false,
        if_exists: false,
        ignore_unknown_user: false,
    }) = stmt
    {
        assert_eq!(
            privileges,
            Privileges::All {
                with_privileges_keyword: false
            }
        );
        assert_eq!(
            objects,
            Some(GrantObjects::Tables(vec![ObjectName::from(vec![
                "db1".into(),
                "*".into()
            ])]))
        );
        if let [Grantee {
            grantee_type: GranteesType::None,
            name: Some(GranteeName::UserHost { user, host }),
        }] = grantees.as_slice()
        {
            assert_eq!(user.value, "jeffrey");
            assert_eq!(user.quote_style, Some('\''));
            assert_eq!(host.value, "%");
            assert_eq!(host.quote_style, Some('\''));
        } else {
            unreachable!()
        }
        assert!(granted_by.is_none());
        assert!(cascade.is_none());
    } else {
        unreachable!()
    }
}

#[test]
fn parse_create_view_algorithm_param() {
    let sql = "CREATE ALGORITHM = MERGE VIEW foo AS SELECT 1";
    let stmt = mysql().verified_stmt(sql);
    if let Statement::CreateView(CreateView {
        params:
            Some(CreateViewParams {
                algorithm,
                definer,
                security,
            }),
        ..
    }) = stmt
    {
        assert_eq!(algorithm, Some(CreateViewAlgorithm::Merge));
        assert!(definer.is_none());
        assert!(security.is_none());
    } else {
        unreachable!()
    }
    mysql().verified_stmt("CREATE ALGORITHM = UNDEFINED VIEW foo AS SELECT 1");
    mysql().verified_stmt("CREATE ALGORITHM = TEMPTABLE VIEW foo AS SELECT 1");
}

#[test]
fn parse_create_view_definer_param() {
    let sql = "CREATE DEFINER = 'jeffrey'@'localhost' VIEW foo AS SELECT 1";
    let stmt = mysql().verified_stmt(sql);
    if let Statement::CreateView(CreateView {
        params:
            Some(CreateViewParams {
                algorithm,
                definer,
                security,
            }),
        ..
    }) = stmt
    {
        assert!(algorithm.is_none());
        if let Some(GranteeName::UserHost { user, host }) = definer {
            assert_eq!(user.value, "jeffrey");
            assert_eq!(user.quote_style, Some('\''));
            assert_eq!(host.value, "localhost");
            assert_eq!(host.quote_style, Some('\''));
        } else {
            unreachable!()
        }
        assert!(security.is_none());
    } else {
        unreachable!()
    }
}

#[test]
fn parse_create_view_security_param() {
    let sql = "CREATE SQL SECURITY DEFINER VIEW foo AS SELECT 1";
    let stmt = mysql().verified_stmt(sql);
    if let Statement::CreateView(CreateView {
        params:
            Some(CreateViewParams {
                algorithm,
                definer,
                security,
            }),
        ..
    }) = stmt
    {
        assert!(algorithm.is_none());
        assert!(definer.is_none());
        assert_eq!(security, Some(CreateViewSecurity::Definer));
    } else {
        unreachable!()
    }
    mysql().verified_stmt("CREATE SQL SECURITY INVOKER VIEW foo AS SELECT 1");
}

#[test]
fn parse_create_view_multiple_params() {
    let sql = "CREATE ALGORITHM = UNDEFINED DEFINER = `root`@`%` SQL SECURITY INVOKER VIEW foo AS SELECT 1";
    let stmt = mysql().verified_stmt(sql);
    if let Statement::CreateView(CreateView {
        params:
            Some(CreateViewParams {
                algorithm,
                definer,
                security,
            }),
        ..
    }) = stmt
    {
        assert_eq!(algorithm, Some(CreateViewAlgorithm::Undefined));
        if let Some(GranteeName::UserHost { user, host }) = definer {
            assert_eq!(user.value, "root");
            assert_eq!(user.quote_style, Some('`'));
            assert_eq!(host.value, "%");
            assert_eq!(host.quote_style, Some('`'));
        } else {
            unreachable!()
        }
        assert_eq!(security, Some(CreateViewSecurity::Invoker));
    } else {
        unreachable!()
    }
}

#[test]
fn parse_longblob_type() {
    let sql = "CREATE TABLE foo (bar LONGBLOB)";
    let stmt = mysql_and_generic().verified_stmt(sql);
    if let Statement::CreateTable(CreateTable { columns, .. }) = stmt {
        assert_eq!(columns.len(), 1);
        assert_eq!(columns[0].data_type, DataType::LongBlob);
    } else {
        unreachable!()
    }
    mysql_and_generic().verified_stmt("CREATE TABLE foo (bar TINYBLOB)");
    mysql_and_generic().verified_stmt("CREATE TABLE foo (bar MEDIUMBLOB)");
    mysql_and_generic().verified_stmt("CREATE TABLE foo (bar TINYTEXT)");
    mysql_and_generic().verified_stmt("CREATE TABLE foo (bar MEDIUMTEXT)");
    mysql_and_generic().verified_stmt("CREATE TABLE foo (bar LONGTEXT)");
}

#[test]
fn parse_begin_without_transaction() {
    mysql().verified_stmt("BEGIN");
}

#[test]
fn parse_geometric_types_srid_option() {
    mysql_and_generic().verified_stmt("CREATE TABLE t (a geometry SRID 4326)");
}

#[test]
fn parse_double_precision() {
    mysql().verified_stmt("CREATE TABLE foo (bar DOUBLE)");
    mysql().verified_stmt("CREATE TABLE foo (bar DOUBLE(11,0))");
    mysql().one_statement_parses_to(
        "CREATE TABLE foo (bar DOUBLE(11, 0))",
        "CREATE TABLE foo (bar DOUBLE(11,0))",
    );
}

#[test]
fn parse_looks_like_single_line_comment() {
    mysql().one_statement_parses_to(
        "UPDATE account SET balance=balance--1 WHERE account_id=5752",
        "UPDATE account SET balance = balance - -1 WHERE account_id = 5752",
    );
    mysql().one_statement_parses_to(
        r#"
            UPDATE account SET balance=balance-- 1
            WHERE account_id=5752
        "#,
        "UPDATE account SET balance = balance WHERE account_id = 5752",
    );
}

#[test]
fn parse_create_trigger() {
    let sql_create_trigger = r#"CREATE TRIGGER emp_stamp BEFORE INSERT ON emp FOR EACH ROW EXECUTE FUNCTION emp_stamp()"#;
    // EXECUTE FUNCTION is the generic/PostgreSQL invocation representation,
    // not a MySQL saved PSM body. Keep its complete original AST assertion.
    let create_stmt =
        TestedDialects::new(vec![Box::new(GenericDialect {})]).verified_stmt(sql_create_trigger);
    assert_eq!(
        create_stmt,
        Statement::CreateTrigger(CreateTrigger {
            mysql_body: None,
            or_alter: false,
            temporary: false,
            or_replace: false,
            is_constraint: false,
            name: ObjectName::from(vec![Ident::new("emp_stamp")]),
            period: Some(TriggerPeriod::Before),
            period_before_table: true,
            events: vec![TriggerEvent::Insert],
            table_name: ObjectName::from(vec![Ident::new("emp")]),
            referenced_table_name: None,
            referencing: vec![],
            trigger_object: Some(TriggerObjectKind::ForEach(TriggerObject::Row)),
            condition: None,
            exec_body: Some(TriggerExecBody {
                exec_type: TriggerExecBodyType::Function,
                func_desc: FunctionDesc {
                    name: ObjectName::from(vec![Ident::new("emp_stamp")]),
                    args: None,
                },
                arguments: vec![],
            }),
            statements_as: false,
            statements: None,
            characteristics: None,
        })
    );
    let Statement::CreateTrigger(mut expected_header) = create_stmt else {
        unreachable!("Expected CREATE TRIGGER statement");
    };
    expected_header.exec_body = None;
    assert_mysql_trigger_source(
        sql_create_trigger,
        "EXECUTE FUNCTION emp_stamp()",
        expected_header,
    );
}

#[test]
fn parse_create_trigger_compound_statement() {
    for (sql, name, table, period, body) in [
        (
            "CREATE TRIGGER mytrigger BEFORE INSERT ON mytable FOR EACH ROW BEGIN SET NEW.a = 1; SET NEW.b = 2; END",
            "mytrigger",
            "mytable",
            TriggerPeriod::Before,
            "BEGIN SET NEW.a = 1; SET NEW.b = 2; END",
        ),
        (
            "CREATE TRIGGER tr AFTER INSERT ON t1 FOR EACH ROW BEGIN INSERT INTO t2 VALUES (NEW.id); END",
            "tr",
            "t1",
            TriggerPeriod::After,
            "BEGIN INSERT INTO t2 VALUES (NEW.id); END",
        ),
    ] {
        let Statement::CreateTrigger(mut expected_header) =
            TestedDialects::new(vec![Box::new(GenericDialect {})]).verified_stmt(sql)
        else {
            unreachable!("Expected CREATE TRIGGER statement");
        };
        let mut statements = mysql().parse_sql_statements(sql).unwrap();
        assert_eq!(statements.len(), 1);
        let Statement::CreateTrigger(trigger) = statements.remove(0) else {
            panic!("native CREATE TRIGGER header");
        };
        assert_eq!(trigger.name.to_string(), name);
        assert_eq!(trigger.table_name.to_string(), table);
        assert_eq!(trigger.period, Some(period));
        assert_eq!(trigger.events, vec![TriggerEvent::Insert]);
        assert_eq!(
            trigger.trigger_object,
            Some(TriggerObjectKind::ForEach(TriggerObject::Row))
        );
        assert_eq!(trigger.mysql_body, Some(MySqlProgramBody::default()));
        assert!(trigger.exec_body.is_none() && trigger.statements.is_none());
        // The filled-string parser is deliberately header-only. Actual saved
        // bytes must be consumed by the original product's PSM callback, not
        // copied into a second portable statement list or a rendered SQL body.
        assert!(expected_header.statements.is_some());
        expected_header.statements = None;
        assert_mysql_trigger_source(sql, body, expected_header);
    }
}

#[test]
fn parse_drop_trigger() {
    let sql_drop_trigger = "DROP TRIGGER emp_stamp;";
    let drop_stmt = mysql().one_statement_parses_to(sql_drop_trigger, "");
    assert_eq!(
        drop_stmt,
        Statement::DropTrigger(DropTrigger {
            if_exists: false,
            trigger_name: ObjectName::from(vec![Ident::new("emp_stamp")]),
            table_name: None,
            option: None,
        })
    );
}

#[test]
fn parse_cast_integers() {
    mysql().verified_expr("CAST(foo AS UNSIGNED)");
    mysql().verified_expr("CAST(foo AS SIGNED)");
    mysql().verified_expr("CAST(foo AS UNSIGNED INTEGER)");
    mysql().verified_expr("CAST(foo AS SIGNED INTEGER)");

    mysql()
        .run_parser_method("CAST(foo AS UNSIGNED(3))", |p| p.parse_expr())
        .expect_err("CAST doesn't allow display width");
    mysql()
        .run_parser_method("CAST(foo AS UNSIGNED(3) INTEGER)", |p| p.parse_expr())
        .expect_err("CAST doesn't allow display width");
    mysql()
        .run_parser_method("CAST(foo AS UNSIGNED INTEGER(3))", |p| p.parse_expr())
        .expect_err("CAST doesn't allow display width");
}

#[test]
fn parse_cast_array() {
    mysql().verified_expr("CAST(foo AS SIGNED ARRAY)");
    mysql()
        .run_parser_method("CAST(foo AS ARRAY)", |p| p.parse_expr())
        .expect_err("ARRAY alone is not a type");
}

#[test]
fn parse_match_against_with_alias() {
    let sql = "SELECT tbl.ProjectID FROM surveys.tbl1 AS tbl WHERE MATCH (tbl.ReferenceID) AGAINST ('AAA' IN BOOLEAN MODE)";
    match mysql().verified_stmt(sql) {
        Statement::Query(query) => match *query.body {
            SetExpr::Select(select) => match select.selection {
                Some(Expr::MatchAgainst {
                    columns,
                    match_value,
                    opt_search_modifier,
                }) => {
                    assert_eq!(
                        columns,
                        vec![ObjectName::from(vec![
                            Ident::new("tbl"),
                            Ident::new("ReferenceID")
                        ])]
                    );
                    assert_eq!(
                        match_value,
                        Box::new(Expr::Value(
                            Value::SingleQuotedString("AAA".to_owned()).with_empty_span()
                        ))
                    );
                    assert_eq!(opt_search_modifier, Some(SearchModifier::InBooleanMode));
                }
                _ => unreachable!(),
            },
            _ => unreachable!(),
        },
        _ => unreachable!(),
    }
}

#[test]
fn test_variable_assignment_using_colon_equal() {
    let sql_select = "SELECT @price := price, @tax := price * 0.1 FROM products WHERE id = 1";
    let stmt = mysql().verified_stmt(sql_select);
    match stmt {
        Statement::Query(query) => {
            let select = query.body.as_select().unwrap();

            assert_eq!(
                select.projection,
                vec![
                    SelectItem::UnnamedExpr(Expr::BinaryOp {
                        left: Box::new(Expr::UserVariable(Ident {
                            value: "price".to_string(),
                            quote_style: None,
                            span: Span::empty(),
                        })),
                        op: BinaryOperator::Assignment,
                        right: Box::new(Expr::Identifier(Ident {
                            value: "price".to_string(),
                            quote_style: None,
                            span: Span::empty(),
                        })),
                    }),
                    SelectItem::UnnamedExpr(Expr::BinaryOp {
                        left: Box::new(Expr::UserVariable(Ident {
                            value: "tax".to_string(),
                            quote_style: None,
                            span: Span::empty(),
                        })),
                        op: BinaryOperator::Assignment,
                        right: Box::new(Expr::BinaryOp {
                            left: Box::new(Expr::Identifier(Ident {
                                value: "price".to_string(),
                                quote_style: None,
                                span: Span::empty(),
                            })),
                            op: BinaryOperator::Multiply,
                            right: Box::new(Expr::Value(
                                (test_utils::number("0.1")).with_empty_span()
                            )),
                        }),
                    }),
                ]
            );

            assert_eq!(
                select.selection,
                Some(Expr::BinaryOp {
                    left: Box::new(Expr::Identifier(Ident {
                        value: "id".to_string(),
                        quote_style: None,
                        span: Span::empty(),
                    })),
                    op: BinaryOperator::Eq,
                    right: Box::new(Expr::Value((test_utils::number("1")).with_empty_span())),
                })
            );
        }
        _ => panic!("Unexpected statement {stmt}"),
    }

    let sql_update =
        "UPDATE products SET price = @new_price := price * 1.1 WHERE category = 'Books'";
    let stmt = mysql().verified_stmt(sql_update);

    match stmt {
        Statement::Update(Update { assignments, .. }) => {
            assert_eq!(
                assignments,
                vec![Assignment {
                    target: AssignmentTarget::ColumnName(ObjectName(vec![
                        ObjectNamePart::Identifier(Ident {
                            value: "price".to_string(),
                            quote_style: None,
                            span: Span::empty(),
                        })
                    ])),
                    value: Expr::BinaryOp {
                        left: Box::new(Expr::UserVariable(Ident {
                            value: "new_price".to_string(),
                            quote_style: None,
                            span: Span::empty(),
                        })),
                        op: BinaryOperator::Assignment,
                        right: Box::new(Expr::BinaryOp {
                            left: Box::new(Expr::Identifier(Ident {
                                value: "price".to_string(),
                                quote_style: None,
                                span: Span::empty(),
                            })),
                            op: BinaryOperator::Multiply,
                            right: Box::new(Expr::Value(
                                (test_utils::number("1.1")).with_empty_span()
                            )),
                        }),
                    },
                }]
            )
        }
        _ => panic!("Unexpected statement {stmt}"),
    }
}

#[test]
fn parse_straight_join() {
    mysql().verified_stmt(
        "SELECT a.*, b.* FROM table_a AS a STRAIGHT_JOIN table_b AS b ON a.b_id = b.id",
    );
    // Without table alias
    mysql()
        .verified_stmt("SELECT a.*, b.* FROM table_a STRAIGHT_JOIN table_b AS b ON a.b_id = b.id");
}

#[test]
fn parse_distinctrow_to_distinct() {
    mysql().one_statement_parses_to(
        "SELECT DISTINCTROW * FROM employees",
        "SELECT DISTINCT * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY DISTINCTROW * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY * FROM employees",
    );
}

#[test]
fn parse_select_straight_join() {
    let select = mysql().verified_only_select(
        "SELECT STRAIGHT_JOIN * FROM employees e JOIN dept_emp d ON e.emp_no = d.emp_no WHERE d.emp_no = 10001",
    );
    assert!(select.select_modifiers.unwrap().straight_join);

    mysql().verified_stmt(
        "SELECT STRAIGHT_JOIN e.emp_no, d.dept_no FROM employees e JOIN dept_emp d ON e.emp_no = d.emp_no",
    );
    mysql().verified_stmt("SELECT DISTINCT STRAIGHT_JOIN emp_no FROM employees");

    let select = mysql().verified_only_select("SELECT * FROM employees");
    assert!(select.select_modifiers.is_none());
}

#[test]
fn parse_select_modifiers() {
    let select = mysql().verified_only_select("SELECT HIGH_PRIORITY * FROM employees");
    assert!(select.select_modifiers.as_ref().unwrap().high_priority);
    assert!(!select.select_modifiers.unwrap().straight_join);

    let select = mysql().verified_only_select("SELECT SQL_SMALL_RESULT * FROM employees");
    assert!(select.select_modifiers.unwrap().sql_small_result);

    let select = mysql().verified_only_select("SELECT SQL_BIG_RESULT * FROM employees");
    assert!(select.select_modifiers.unwrap().sql_big_result);

    let select = mysql().verified_only_select("SELECT SQL_BUFFER_RESULT * FROM employees");
    assert!(select.select_modifiers.unwrap().sql_buffer_result);

    let select = mysql().verified_only_select("SELECT SQL_NO_CACHE * FROM employees");
    assert!(select.select_modifiers.unwrap().sql_no_cache);

    let select = mysql().verified_only_select("SELECT SQL_CALC_FOUND_ROWS * FROM employees");
    assert!(select.select_modifiers.unwrap().sql_calc_found_rows);

    let select = mysql().verified_only_select(
        "SELECT HIGH_PRIORITY STRAIGHT_JOIN SQL_SMALL_RESULT SQL_BIG_RESULT SQL_BUFFER_RESULT SQL_NO_CACHE SQL_CALC_FOUND_ROWS * FROM employees",
    );
    assert!(select.select_modifiers.as_ref().unwrap().high_priority);
    assert!(select.select_modifiers.as_ref().unwrap().straight_join);
    assert!(select.select_modifiers.as_ref().unwrap().sql_small_result);
    assert!(select.select_modifiers.as_ref().unwrap().sql_big_result);
    assert!(select.select_modifiers.as_ref().unwrap().sql_buffer_result);
    assert!(select.select_modifiers.as_ref().unwrap().sql_no_cache);
    assert!(select.select_modifiers.unwrap().sql_calc_found_rows);

    mysql().verified_stmt("SELECT DISTINCT HIGH_PRIORITY emp_no FROM employees");
    mysql().verified_stmt("SELECT DISTINCT SQL_CALC_FOUND_ROWS emp_no FROM employees");
    mysql().verified_stmt("SELECT HIGH_PRIORITY STRAIGHT_JOIN e.emp_no, d.dept_no FROM employees e JOIN dept_emp d ON e.emp_no = d.emp_no");
}

#[test]
fn parse_select_modifiers_any_order() {
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY DISTINCT * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT SQL_CALC_FOUND_ROWS DISTINCT HIGH_PRIORITY * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY SQL_CALC_FOUND_ROWS * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY DISTINCT SQL_SMALL_RESULT * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY SQL_SMALL_RESULT * FROM employees",
    );

    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY DISTINCTROW * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY * FROM employees",
    );

    mysql().verified_stmt("SELECT ALL * FROM employees");
    mysql().verified_stmt("SELECT ALL HIGH_PRIORITY * FROM employees");
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY ALL * FROM employees",
        "SELECT ALL HIGH_PRIORITY * FROM employees",
    );

    let select = mysql().verified_only_select_with_canonical(
        "SELECT HIGH_PRIORITY DISTINCT * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY * FROM employees",
    );
    assert!(select.select_modifiers.unwrap().high_priority);
    assert!(matches!(select.distinct, Some(Distinct::Distinct)));

    let select = mysql().verified_only_select_with_canonical(
        "SELECT SQL_CALC_FOUND_ROWS ALL HIGH_PRIORITY * FROM employees",
        "SELECT ALL HIGH_PRIORITY SQL_CALC_FOUND_ROWS * FROM employees",
    );
    assert!(select.select_modifiers.as_ref().unwrap().high_priority);
    assert!(select.select_modifiers.unwrap().sql_calc_found_rows);
    assert_eq!(select.distinct, Some(Distinct::All))
}

#[test]
fn parse_select_modifiers_can_be_repeated() {
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY HIGH_PRIORITY * FROM employees",
        "SELECT HIGH_PRIORITY * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT SQL_CALC_FOUND_ROWS SQL_CALC_FOUND_ROWS * FROM employees",
        "SELECT SQL_CALC_FOUND_ROWS * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT STRAIGHT_JOIN STRAIGHT_JOIN * FROM employees",
        "SELECT STRAIGHT_JOIN * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT SQL_NO_CACHE SQL_NO_CACHE * FROM employees",
        "SELECT SQL_NO_CACHE * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY DISTINCT HIGH_PRIORITY * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT SQL_CALC_FOUND_ROWS DISTINCT SQL_CALC_FOUND_ROWS * FROM employees",
        "SELECT DISTINCT SQL_CALC_FOUND_ROWS * FROM employees",
    );
}

#[test]
fn parse_select_modifiers_canonical_ordering() {
    mysql().one_statement_parses_to(
        "SELECT SQL_CALC_FOUND_ROWS SQL_NO_CACHE SQL_BUFFER_RESULT SQL_BIG_RESULT SQL_SMALL_RESULT STRAIGHT_JOIN HIGH_PRIORITY * FROM employees",
        "SELECT HIGH_PRIORITY STRAIGHT_JOIN SQL_SMALL_RESULT SQL_BIG_RESULT SQL_BUFFER_RESULT SQL_NO_CACHE SQL_CALC_FOUND_ROWS * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT SQL_NO_CACHE DISTINCT SQL_CALC_FOUND_ROWS * FROM employees",
        "SELECT DISTINCT SQL_NO_CACHE SQL_CALC_FOUND_ROWS * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY STRAIGHT_JOIN DISTINCT SQL_SMALL_RESULT * FROM employees",
        "SELECT DISTINCT HIGH_PRIORITY STRAIGHT_JOIN SQL_SMALL_RESULT * FROM employees",
    );
    mysql().one_statement_parses_to(
        "SELECT HIGH_PRIORITY ALL STRAIGHT_JOIN * FROM employees",
        "SELECT ALL HIGH_PRIORITY STRAIGHT_JOIN * FROM employees",
    );
}

#[test]
fn parse_select_modifiers_errors() {
    assert!(mysql()
        .parse_sql_statements("SELECT DISTINCT DISTINCT * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT DISTINCTROW DISTINCTROW * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT DISTINCT DISTINCTROW * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT ALL DISTINCT * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT DISTINCT ALL * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT ALL DISTINCTROW * FROM t")
        .is_err());
    assert!(mysql()
        .parse_sql_statements("SELECT ALL ALL * FROM t")
        .is_err());
}

#[test]
fn mysql_foreign_key_with_index_name() {
    mysql().verified_stmt(
        "CREATE TABLE orders (customer_id INT, INDEX idx_customer (customer_id), CONSTRAINT fk_customer FOREIGN KEY idx_customer (customer_id) REFERENCES customers(id))",
    );
}

#[test]
fn parse_drop_index() {
    let sql = "DROP INDEX idx_name ON table_name";
    match mysql().verified_stmt(sql) {
        Statement::Drop {
            alter_options: _,
            object_type,
            if_exists,
            names,
            cascade,
            restrict,
            purge,
            temporary,
            table,
            concurrently: false,
        } => {
            assert!(!if_exists);
            assert_eq!(ObjectType::Index, object_type);
            assert_eq!(
                vec!["idx_name"],
                names.iter().map(ToString::to_string).collect::<Vec<_>>()
            );
            assert!(!cascade);
            assert!(!restrict);
            assert!(!purge);
            assert!(!temporary);
            assert!(table.is_some());
            assert_eq!("table_name", table.unwrap().to_string());
        }
        _ => unreachable!(),
    }
}

#[test]
fn parse_alter_table_drop_index() {
    assert_matches!(
        alter_table_op(
            mysql_and_generic().verified_stmt("ALTER TABLE tab DROP INDEX idx_index")
        ),
        AlterTableOperation::DropIndex { name } if name.value == "idx_index"
    );
}

#[test]
fn parse_json_member_of() {
    mysql().verified_stmt(r#"SELECT 17 MEMBER OF('[23, "abc", 17, "ab", 10]')"#);
    let sql = r#"SELECT 'ab' MEMBER OF('[23, "abc", 17, "ab", 10]')"#;
    let stmt = mysql().verified_stmt(sql);
    match stmt {
        Statement::Query(query) => {
            let select = query.body.as_select().unwrap();
            assert_eq!(
                select.projection,
                vec![SelectItem::UnnamedExpr(Expr::MemberOf(MemberOf {
                    value: Box::new(Expr::Value(
                        Value::SingleQuotedString("ab".to_string()).into()
                    )),
                    array: Box::new(Expr::Value(
                        Value::SingleQuotedString(r#"[23, "abc", 17, "ab", 10]"#.to_string())
                            .into()
                    )),
                }))]
            );
        }
        _ => panic!("Unexpected statement {stmt}"),
    }
}

#[test]
fn parse_show_charset() {
    let res = mysql().verified_stmt("SHOW CHARACTER SET");
    assert_eq!(
        res,
        Statement::ShowCharset(ShowCharset {
            is_shorthand: false,
            filter: None
        })
    );
    mysql().verified_stmt("SHOW CHARACTER SET LIKE 'utf8mb4%'");
    mysql().verified_stmt("SHOW CHARSET WHERE charset = 'utf8mb4%'");
    mysql().verified_stmt("SHOW CHARSET LIKE 'utf8mb4%'");
}

#[test]
fn test_ddl_with_index_using() {
    let columns = "(name, age DESC)";
    let using = "USING BTREE";

    for sql in [
        format!("CREATE INDEX idx_name ON test {using} {columns}"),
        format!("CREATE TABLE foo (name VARCHAR(255), age INT, KEY idx_name {using} {columns})"),
        format!("ALTER TABLE foo ADD KEY idx_name {using} {columns}"),
        format!("CREATE INDEX idx_name ON test{columns} {using}"),
        format!("CREATE TABLE foo (name VARCHAR(255), age INT, KEY idx_name {columns} {using})"),
        format!("ALTER TABLE foo ADD KEY idx_name {columns} {using}"),
    ] {
        let canonical = sql.replace("ON test(", "ON test (");
        mysql_and_generic().one_statement_parses_to(&sql, &canonical);
    }
}

#[test]
fn test_create_index_options() {
    mysql_and_generic().one_statement_parses_to(
        "CREATE INDEX idx_name ON t(c1, c2) USING HASH LOCK = SHARED",
        "CREATE INDEX idx_name ON t (c1, c2) USING HASH LOCK = SHARED",
    );
    mysql_and_generic().one_statement_parses_to(
        "CREATE INDEX idx_name ON t(c1, c2) USING BTREE ALGORITHM = INPLACE",
        "CREATE INDEX idx_name ON t (c1, c2) USING BTREE ALGORITHM = INPLACE",
    );
    mysql_and_generic().one_statement_parses_to(
        "CREATE INDEX idx_name ON t(c1, c2) USING BTREE LOCK = EXCLUSIVE ALGORITHM = DEFAULT",
        "CREATE INDEX idx_name ON t (c1, c2) USING BTREE LOCK = EXCLUSIVE ALGORITHM = DEFAULT",
    );
}

#[test]
fn test_optimizer_hints() {
    let mysql_dialect = mysql_and_generic();

    // ~ selects
    mysql_dialect.verified_stmt(
        "\
       SELECT /*+ SET_VAR(optimizer_switch = 'mrr_cost_based=off') \
                  SET_VAR(max_heap_table_size = 1G) */ 1",
    );

    mysql_dialect.verified_stmt(
        "\
       SELECT /*+ SET_VAR(target_partitions=1) */ * FROM \
           (SELECT /*+ SET_VAR(target_partitions=8) */ * FROM t1 LIMIT 1) AS dt",
    );

    // ~ inserts / replace
    mysql_dialect.verified_stmt(
        "\
       INSERT /*+ RESOURCE_GROUP(Batch) */ \
       INTO t2 VALUES (2)",
    );

    mysql_dialect.verified_stmt(
        "\
       REPLACE /*+ foobar */ INTO test \
       VALUES (1, 'Old', '2014-08-20 18:47:00')",
    );

    // ~ updates
    mysql_dialect.verified_stmt(
        "\
       UPDATE /*+ quux */ table_name \
       SET column1 = 1 \
       WHERE 1 = 1",
    );

    // ~ deletes
    mysql_dialect.verified_stmt(
        "\
       DELETE /*+ foobar */ FROM table_name",
    );

    // An internal `+` does not turn an ordinary comment into a hint.
    let select =
        mysql_dialect.verified_only_select_with_canonical("SELECT /*abc+ text */ 1", "SELECT 1");
    assert!(select.optimizer_hints.is_empty());

    // Only the comment with `+` immediately after its delimiter is a hint.
    let select = mysql_dialect
        .verified_only_select_with_canonical("SELECT /*+ A */ /*x2+ B */ 1", "SELECT /*+ A */ 1");
    assert_eq!(select.optimizer_hints.len(), 1);
    assert_eq!(select.optimizer_hints[0].prefix, "");
    assert_eq!(select.optimizer_hints[0].text, " A ");

    // Ordinary comments are skipped, including comments with an internal `+`.
    let select = mysql_dialect.verified_only_select_with_canonical(
        "SELECT /*+ A */ /* Regular comment */ /*x2+ B */ 1",
        "SELECT /*+ A */ 1",
    );
    assert_eq!(select.optimizer_hints.len(), 1);
    assert_eq!(select.optimizer_hints[0].prefix, "");
    assert_eq!(select.optimizer_hints[0].text, " A ");

    // The same marker rule applies to INSERT/UPDATE/DELETE.
    mysql_dialect.one_statement_parses_to(
        "INSERT /*abc+ append */ INTO t2 VALUES (2)",
        "INSERT INTO t2 VALUES (2)",
    );
    mysql_dialect.one_statement_parses_to(
        "UPDATE /*abc+ PARALLEL */ table_name SET column1 = 1",
        "UPDATE table_name SET column1 = 1",
    );
    mysql_dialect.one_statement_parses_to(
        "DELETE /*abc+ ENABLE_DML */ FROM table_name",
        "DELETE FROM table_name",
    );
}

#[test]
fn parse_create_database_with_charset() {
    // Test DEFAULT CHARACTER SET with = sign
    mysql_and_generic().verified_stmt("CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4");

    // Test DEFAULT CHARACTER SET without = sign (normalized form)
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb DEFAULT CHARACTER SET = utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4",
    );

    // Test CHARACTER SET without DEFAULT
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb CHARACTER SET utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4",
    );

    // Test CHARSET shorthand
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb CHARSET utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4",
    );

    // Test DEFAULT CHARSET shorthand
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb DEFAULT CHARSET utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4",
    );

    // Test DEFAULT COLLATE
    mysql_and_generic().verified_stmt("CREATE DATABASE mydb DEFAULT COLLATE utf8mb4_unicode_ci");

    // Test COLLATE without DEFAULT
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb COLLATE utf8mb4_unicode_ci",
        "CREATE DATABASE mydb DEFAULT COLLATE utf8mb4_unicode_ci",
    );

    // Test both CHARACTER SET and COLLATE together
    mysql_and_generic().verified_stmt(
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4 DEFAULT COLLATE utf8mb4_unicode_ci",
    );

    // Test IF NOT EXISTS with CHARACTER SET
    mysql_and_generic()
        .verified_stmt("CREATE DATABASE IF NOT EXISTS mydb DEFAULT CHARACTER SET utf16");

    // Test the exact syntax from the issue
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE IF NOT EXISTS noria DEFAULT CHARACTER SET = utf16",
        "CREATE DATABASE IF NOT EXISTS noria DEFAULT CHARACTER SET utf16",
    );
}

#[test]
fn parse_create_database_with_charset_errors() {
    // Missing charset name after CHARACTER SET
    assert!(mysql_and_generic()
        .parse_sql_statements("CREATE DATABASE mydb DEFAULT CHARACTER SET")
        .is_err());

    // Missing charset name after CHARSET
    assert!(mysql_and_generic()
        .parse_sql_statements("CREATE DATABASE mydb CHARSET")
        .is_err());

    // Missing collation name after COLLATE
    assert!(mysql_and_generic()
        .parse_sql_statements("CREATE DATABASE mydb DEFAULT COLLATE")
        .is_err());

    // Equals sign but no value
    assert!(mysql_and_generic()
        .parse_sql_statements("CREATE DATABASE mydb CHARACTER SET =")
        .is_err());
}

#[test]
fn parse_create_database_with_charset_option_ordering() {
    // MySQL allows COLLATE before CHARACTER SET - output is normalized to CHARACTER SET first
    // (matches MySQL's own SHOW CREATE DATABASE output order)
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb DEFAULT COLLATE utf8mb4_unicode_ci DEFAULT CHARACTER SET utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4 DEFAULT COLLATE utf8mb4_unicode_ci",
    );

    // COLLATE first without DEFAULT keywords
    mysql_and_generic().one_statement_parses_to(
        "CREATE DATABASE mydb COLLATE utf8mb4_unicode_ci CHARACTER SET utf8mb4",
        "CREATE DATABASE mydb DEFAULT CHARACTER SET utf8mb4 DEFAULT COLLATE utf8mb4_unicode_ci",
    );
}

#[test]
fn parse_adjacent_string_literal_concatenation() {
    let sql = r#"SELECT 'M' "y" 'S' "q" 'l'"#;
    mysql().one_statement_parses_to(sql, r"SELECT 'MySql'");
}

#[test]
fn mysql_check_alter_has_typed_identity_and_native_enforcement_syntax() {
    use sqlparser::dialect::Dialect;
    assert!(MySqlDialect {}.supports_check_constraint_enforcement());
    assert!(!GenericDialect {}.supports_check_constraint_enforcement());
    for (sql, expected) in [
        (
            "ALTER TABLE t DROP CHECK ck",
            AlterTableOperation::DropCheck {
                name: Ident::new("ck"),
            },
        ),
        (
            "ALTER TABLE t ALTER CHECK ck ENFORCED",
            AlterTableOperation::AlterCheck {
                name: Ident::new("ck"),
                enforced: true,
            },
        ),
        (
            "ALTER TABLE t ALTER CHECK ck NOT ENFORCED",
            AlterTableOperation::AlterCheck {
                name: Ident::new("ck"),
                enforced: false,
            },
        ),
        (
            "ALTER TABLE t ALTER CONSTRAINT ck NOT ENFORCED",
            AlterTableOperation::AlterConstraintEnforcement {
                name: Ident::new("ck"),
                enforced: false,
            },
        ),
    ] {
        let Statement::AlterTable(alter) = mysql().verified_stmt(sql) else {
            panic!("ALTER TABLE")
        };
        assert_eq!(alter.operations, vec![expected]);
    }
    mysql().verified_stmt("ALTER TABLE `表` DROP CHECK `检查`, ALTER CHECK `另一` NOT ENFORCED");
    let mode = MySqlDialect::with_options(true, true, true);
    assert!(mode.supports_check_constraint_enforcement());
    let statements = sqlparser::parser::Parser::parse_sql(
        &mode,
        "ALTER TABLE \"表\" ALTER CHECK \"检查\" NOT ENFORCED",
    )
    .unwrap();
    assert!(
        matches!(&statements[0], Statement::AlterTable(alter) if matches!(&alter.operations[0], AlterTableOperation::AlterCheck { name, enforced: false } if name.value == "检查"))
    );
    for sql in [
        "ALTER TABLE t DROP CHECK IF EXISTS ck",
        "ALTER TABLE t DROP CHECK ck CASCADE",
        "ALTER TABLE t DROP CONSTRAINT IF EXISTS ck",
        "ALTER TABLE t ALTER CHECK ck",
        "ALTER TABLE t ALTER CONSTRAINT ck DEFERRABLE",
        "ALTER TABLE t ALTER CHECK ck NOT",
    ] {
        assert!(mysql().parse_sql_statements(sql).is_err(), "{sql}");
    }
    mysql().verified_stmt("ALTER TABLE t DROP CONSTRAINT ck RESTRICT");
    // The default/shared dialect keeps its pre-existing generic clause.
    let statements = test_utils::TestedDialects::new(vec![Box::new(GenericDialect {})])
        .parse_sql_statements("ALTER TABLE t DROP CONSTRAINT IF EXISTS ck CASCADE")
        .unwrap();
    assert!(
        matches!(&statements[0], Statement::AlterTable(alter) if matches!(alter.operations[0], AlterTableOperation::DropConstraint { if_exists: true, .. }))
    );
    let pg =
        test_utils::TestedDialects::new(vec![Box::new(sqlparser::dialect::PostgreSqlDialect {})]);
    for sql in [
        "ALTER TABLE t DROP CHECK ck",
        "ALTER TABLE t ALTER CHECK ck ENFORCED",
        "ALTER TABLE t ALTER CONSTRAINT ck NOT ENFORCED",
    ] {
        assert!(
            pg.parse_sql_statements(sql).is_err(),
            "MySQL CHECK grammar must not change PostgreSQL: {sql}"
        );
    }
}

#[test]
fn mysql_explain_for_connection_is_a_literal_target() {
    use sqlparser::ast::Spanned;
    for sql in [
        "EXPLAIN FOR CONNECTION 0",
        "DESC FOR CONNECTION 0",
        "DESCRIBE FORMAT=JSON FOR CONNECTION 7",
        "EXPLAIN FOR CONNECTION 18446744073709551615",
        "EXPLAIN FORMAT=TRADITIONAL FOR CONNECTION 7",
        "EXPLAIN FORMAT=JSON FOR CONNECTION 7",
        "EXPLAIN FORMAT=TREE FOR CONNECTION 7",
        // Native parses this form; the MySQL executor rejects ANALYZE with 1235.
        "EXPLAIN ANALYZE FOR CONNECTION 7",
    ] {
        let statement = mysql().verified_stmt(sql);
        assert!(matches!(statement, Statement::ExplainForConnection { .. }));
        assert_eq!(statement.span(), Span::empty());
    }
    for sql in [
        "EXPLAIN FOR CONNECTION -1",
        "EXPLAIN FOR CONNECTION +1",
        "EXPLAIN FOR CONNECTION 1.0",
        "EXPLAIN FOR CONNECTION 18446744073709551616",
        "EXPLAIN FOR CONNECTION ?",
        "EXPLAIN FOR CONNECTION @id",
        "EXPLAIN FOR CONNECTION 1 + 1",
        "EXPLAIN EXPLAIN FOR CONNECTION 1",
        "EXPLAIN VERBOSE FOR CONNECTION 1",
        "EXPLAIN FOR CONNECTION X'01'",
        "EXPLAIN FOR CONNECTION b'1'",
    ] {
        assert!(mysql().parse_sql_statements(sql).is_err(), "{sql}");
    }
    mysql().one_statement_parses_to(
        "EXPLAIN FOR CONNECTION 0xFFFFFFFF",
        "EXPLAIN FOR CONNECTION 4294967295",
    );
    assert!(TestedDialects::new(vec![Box::new(GenericDialect {})])
        .parse_sql_statements("EXPLAIN FOR CONNECTION 1")
        .is_err());
}

#[cfg(feature = "serde")]
#[test]
fn mysql_explain_for_connection_serde_preserves_target() {
    let statement = mysql().verified_stmt("EXPLAIN FORMAT=JSON FOR CONNECTION 19");
    let encoded = serde_json::to_string(&statement).unwrap();
    let decoded: Statement = serde_json::from_str(&encoded).unwrap();
    assert_eq!(statement, decoded);
}

#[cfg(feature = "visitor")]
#[test]
fn mysql_explain_for_connection_has_no_executable_child() {
    let statement = mysql().verified_stmt("EXPLAIN FOR CONNECTION 19");
    let mut expressions = 0;
    let mut relations = 0;
    let _ = sqlparser::ast::visit_expressions(&statement, |_| {
        expressions += 1;
        std::ops::ControlFlow::<()>::Continue(())
    });
    let _ = sqlparser::ast::visit_relations(&statement, |_| {
        relations += 1;
        std::ops::ControlFlow::<()>::Continue(())
    });
    assert_eq!((expressions, relations), (0, 0));
}

#[test]
fn explain_connection_hex_identifier_uses_native_signed_saturation_before_thread_cast() {
    for (source, expected) in [
        ("0x7FFFFFFFFFFFFFFF", i64::MAX as u64),
        ("0x8000000000000000", i64::MAX as u64),
        ("0xFFFFFFFFFFFFFFFFFFFFFFFF", i64::MAX as u64),
        ("0x000000000000000000000001", 1),
    ] {
        let statement = mysql().one_statement_parses_to(
            &format!("EXPLAIN FOR CONNECTION {source}"),
            &format!("EXPLAIN FOR CONNECTION {expected}"),
        );
        let Statement::ExplainForConnection { connection_id, .. } = statement else {
            panic!("expected native connection EXPLAIN");
        };
        assert_eq!(connection_id, expected);
    }
}

#[test]
fn portable_table_comments_keep_decoded_shapes_real_spans_and_existing_dialect_behavior() {
    for (sql, expected) in [
        (
            "CREATE TABLE comment_shape (v INT) COMMENT 'plain'",
            CommentDef::WithoutEq("plain".into()),
        ),
        (
            "CREATE TABLE comment_shape (v INT) COMMENT = 'equal'",
            CommentDef::WithEq("equal".into()),
        ),
    ] {
        let statement = mysql().verified_stmt(sql);
        let Statement::CreateTable(create) = statement else {
            panic!("CREATE table");
        };
        assert_eq!(create.comment, Some(expected));
    }
    let mut statements = sqlparser::parser::Parser::parse_sql(
        &MySqlDialect {},
        "ALTER TABLE comment_shape COMMENT = 'span'",
    )
    .unwrap();
    assert_eq!(statements.len(), 1);
    let statement = statements.remove(0);
    let Statement::AlterTable(alter) = &statement else {
        panic!("ALTER table");
    };
    let comment = alter.comment.as_ref().unwrap();
    assert_eq!(
        comment.value.value,
        Value::SingleQuotedString("span".into())
    );
    assert_ne!(comment.value.span, Span::empty());
    assert_eq!(comment.value.span, comment.value_token.0.span);
    assert_eq!(
        comment.span(),
        comment
            .comment_token
            .0
            .span
            .union(&comment.value_token.0.span)
    );
    #[cfg(feature = "serde")]
    {
        let encoded = serde_json::to_string(&statement).unwrap();
        assert_eq!(
            serde_json::from_str::<Statement>(&encoded).unwrap(),
            statement
        );
    }
    #[cfg(feature = "visitor")]
    {
        struct Comments(usize);
        impl Visitor for Comments {
            type Break = ();
            fn pre_visit_value(
                &mut self,
                value: &ValueWithSpan,
            ) -> std::ops::ControlFlow<Self::Break> {
                if value.value == Value::SingleQuotedString("span".into()) {
                    self.0 += 1;
                }
                std::ops::ControlFlow::Continue(())
            }
        }
        let mut values = Comments(0);
        let _ = Visit::visit(&statement, &mut values);
        assert_eq!(values.0, 1);
    }
    let Statement::AlterTable(alter) = TestedDialects::new(vec![Box::new(GenericDialect {})])
        .verified_stmt("ALTER TABLE comment_shape COMMENT = 'span'")
    else {
        panic!("portable ALTER");
    };
    assert_eq!(
        alter.comment.unwrap().value.value,
        Value::SingleQuotedString("span".into())
    );
}

#[test]
fn mysql_alter_partition_tail_is_one_final_noncomma_action_and_renders_after_comment() {
    for sql in [
        "ALTER TABLE t ADD COLUMN v INT PARTITION BY HASH(id) PARTITIONS 3",
        "ALTER TABLE t CONVERT TO CHARACTER SET utf8mb4, COMMENT='tail' PARTITION BY KEY(id) PARTITIONS 2",
        "ALTER TABLE t DROP COLUMN v, ADD COLUMN replacement INT REMOVE PARTITIONING",
        "ALTER TABLE t ALGORITHM=COPY, LOCK=EXCLUSIVE REMOVE PARTITIONING",
        "ALTER TABLE t COMMENT='tail' REMOVE PARTITIONING",
        "ALTER TABLE t PARTITION BY RANGE(id) (PARTITION p0 VALUES LESS THAN (10), PARTITION pmax VALUES LESS THAN MAXVALUE)",
    ] {
        let mut statements = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).unwrap();
        assert_eq!(statements.len(), 1, "{sql}");
        let statement = statements.remove(0);
        let Statement::AlterTable(alter) = &statement else {
            panic!("ALTER table");
        };
        assert!(
            matches!(
                alter.operations.last(),
                Some(AlterTableOperation::SetOptionsParens {
                    options: AlterTableSetOperation::MySqlPartition(
                        MySqlPartitionMaintenance::PartitionBy(_)
                            | MySqlPartitionMaintenance::RemovePartitioning
                    )
                })
            ),
            "{sql}"
        );
        let rendered = statement.to_string();
        assert!(!rendered.contains(", PARTITION BY"), "{rendered}");
        assert!(!rendered.contains(", REMOVE PARTITIONING"), "{rendered}");
        if let Some(comment) = &alter.comment {
            assert_ne!(comment.value.span, Span::empty());
            assert!(
                rendered.find("COMMENT").unwrap()
                    < rendered
                        .find(if sql.contains("REMOVE") {
                            "REMOVE PARTITIONING"
                        } else {
                            "PARTITION BY"
                        })
                        .unwrap()
            );
        }
        let reparsed = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, &rendered).unwrap();
        assert_eq!(reparsed.len(), 1);
        assert_eq!(reparsed[0].to_string(), rendered);
        #[cfg(feature = "serde")]
        {
            let bytes = serde_json::to_vec(&statement).unwrap();
            assert_eq!(
                serde_json::from_slice::<Statement>(&bytes).unwrap(),
                statement
            );
        }
    }
}

#[test]
fn mysql_alter_partition_tail_rejects_commas_duplicates_and_other_maintenance_actions() {
    for sql in [
        "ALTER TABLE t ADD COLUMN v INT, PARTITION BY HASH(id) PARTITIONS 2",
        "ALTER TABLE t ADD COLUMN v INT, REMOVE PARTITIONING",
        "ALTER TABLE t REMOVE PARTITIONING, ADD COLUMN v INT",
        "ALTER TABLE t PARTITION BY HASH(id) PARTITIONS 2, COMMENT='after'",
        "ALTER TABLE t REMOVE PARTITIONING REMOVE PARTITIONING",
        "ALTER TABLE t PARTITION BY HASH(id) PARTITIONS 2 PARTITION BY HASH(id) PARTITIONS 3",
        "ALTER TABLE t ADD PARTITION PARTITIONS 1 REMOVE PARTITIONING",
        "ALTER TABLE t ADD COLUMN v INT, TRUNCATE PARTITION ALL",
        "ALTER TABLE t DROP PARTITION p0, COMMENT='mixed'",
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(),
            "{sql}"
        );
    }
    for sql in [
        "ALTER TABLE t ALGORITHM=DEFAULT, TRUNCATE PARTITION ALL",
        "ALTER TABLE t ALGORITHM=COPY, LOCK=EXCLUSIVE, ADD PARTITION PARTITIONS 1",
    ] {
        let statements = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).unwrap();
        assert_eq!(statements.len(), 1);
        let Statement::AlterTable(alter) = &statements[0] else {
            panic!("ALTER");
        };
        assert!(matches!(
            alter.operations[0],
            AlterTableOperation::Algorithm { .. }
        ));
        assert!(matches!(
            alter.operations.last(),
            Some(AlterTableOperation::SetOptionsParens {
                options: AlterTableSetOperation::MySqlPartition(_)
            })
        ));
    }
}

#[test]
fn mysql_partition_tail_capability_is_forwarded_without_enabling_other_dialects() {
    use sqlparser::dialect::Dialect;
    assert!(MySqlDialect {}.supports_alter_table_partition_tail());
    assert!(!GenericDialect {}.supports_alter_table_partition_tail());
    let sql = "ALTER TABLE t ADD COLUMN v INT REMOVE PARTITIONING";
    assert!(sqlparser::parser::Parser::parse_sql(&GenericDialect {}, sql).is_err());
    assert!(
        sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::PostgreSqlDialect {}, sql)
            .is_err()
    );
    for ansi_quotes in [false, true] {
        for no_backslash_escapes in [false, true] {
            let dialect = MySqlDialect::with_options(ansi_quotes, false, no_backslash_escapes);
            assert!(dialect.supports_alter_table_partition_tail());
            assert!(sqlparser::parser::Parser::parse_sql(&dialect, sql).is_ok());
        }
    }
}
#[test]
fn mysql_native_subquery_hint_directives_keep_query_block_and_strategy_roles_inline() {
    let subquery = MySqlHintDirective::Subquery {
        query_block: Some("actual_qb".into()),
        materialization: false,
    };
    let semijoin = MySqlHintDirective::Semijoin {
        query_block: Some("actual_qb".into()),
        enabled: false,
        strategies: (1 << 10) | (1 << 14),
    };
    assert_eq!(subquery, subquery.clone());
    assert_eq!(semijoin, semijoin.clone());
    assert_ne!(
        subquery,
        MySqlHintDirective::Subquery {
            query_block: Some("other_qb".into()),
            materialization: false
        }
    );
    assert_ne!(
        semijoin,
        MySqlHintDirective::Semijoin {
            query_block: Some("actual_qb".into()),
            enabled: false,
            strategies: 0
        }
    );
    assert_ne!(
        semijoin,
        MySqlHintDirective::Semijoin {
            query_block: Some("actual_qb".into()),
            enabled: true,
            strategies: (1 << 10) | (1 << 14)
        }
    );
    #[cfg(feature = "serde")]
    for directive in [subquery, semijoin] {
        let encoded = serde_json::to_string(&directive).unwrap();
        assert_eq!(
            serde_json::from_str::<MySqlHintDirective>(&encoded).unwrap(),
            directive
        );
    }
}

#[test]
fn mysql_engine_attribute_declarations_are_ordered_system_strings_in_all_syntax_slots() {
    let dialect = MySqlDialect {};
    for sql in [
        "CREATE TABLE q9(c INT SECONDARY_ENGINE_ATTRIBUTE='null', PRIMARY KEY(c) SECONDARY_ENGINE_ATTRIBUTE='{}', KEY k(c) ENGINE_ATTRIBUTE='[]') SECONDARY_ENGINE_ATTRIBUTE='true'",
        "ALTER TABLE q9 ADD c INT SECONDARY_ENGINE_ATTRIBUTE='null'",
        "ALTER TABLE q9 MODIFY c INT SECONDARY_ENGINE_ATTRIBUTE='[]'",
        "ALTER TABLE q9 CHANGE c d INT SECONDARY_ENGINE_ATTRIBUTE='false'",
        "ALTER TABLE q9 ADD PRIMARY KEY(c) SECONDARY_ENGINE_ATTRIBUTE='{}'",
        "CREATE INDEX k ON q9(c) SECONDARY_ENGINE_ATTRIBUTE='[1]'",
        "ALTER TABLE q9 SECONDARY_ENGINE_ATTRIBUTE='{}' SECONDARY_ENGINE_ATTRIBUTE=''",
    ] {
        let statements = sqlparser::parser::Parser::parse_sql(&dialect, sql).unwrap();
        let displayed = statements[0].to_string();
        let restored = sqlparser::parser::Parser::parse_sql(&dialect, &displayed).unwrap();
        assert_eq!(restored, statements, "{sql}: {displayed}");
        assert!(displayed.contains("ENGINE_ATTRIBUTE"));
        #[cfg(feature = "serde")]
        assert_eq!(
            serde_json::from_str::<Vec<Statement>>(&serde_json::to_string(&statements).unwrap())
                .unwrap(),
            statements
        );
    }
    let statements = sqlparser::parser::Parser::parse_sql(
        &dialect,
        "CREATE TABLE q9(c INT) SECONDARY_ENGINE_ATTRIBUTE='{}' SECONDARY_ENGINE_ATTRIBUTE='null'",
    )
    .unwrap();
    let Statement::CreateTable(table) = &statements[0] else {
        panic!("table")
    };
    let CreateTableOptions::Plain(options) = &table.table_options else {
        panic!("plain options")
    };
    assert_eq!(
        options.len(),
        2,
        "every reduction retained before last-wins consumer"
    );
}

#[test]
fn mysql_engine_attribute_grammar_rejects_non_text_and_adjacent_expression_roles() {
    let dialect = MySqlDialect {};
    for value in [
        "NULL",
        "?",
        "1",
        "N'{}'",
        "X'7b7d'",
        "_utf8mb4'{}'",
        "'{}' '{}'",
        "JSON_OBJECT()",
    ] {
        for prefix in [
            "CREATE TABLE q9(c INT) SECONDARY_ENGINE_ATTRIBUTE=",
            "CREATE TABLE q9(c INT SECONDARY_ENGINE_ATTRIBUTE=",
        ] {
            let sql = format!(
                "{prefix}{value}{}",
                if prefix.ends_with("INT SECONDARY_ENGINE_ATTRIBUTE=") {
                    ")"
                } else {
                    ""
                }
            );
            assert!(
                sqlparser::parser::Parser::parse_sql(&dialect, &sql).is_err(),
                "{sql}"
            );
        }
    }
}

#[test]
fn parse_character_array_cast_retains_charset_and_binary_modifier_without_changing_convert() {
    for sql in [
        "CAST(foo AS CHAR(4) CHARACTER SET binary ARRAY)",
        "CAST(foo AS CHAR(4) CHARACTER SET utf8mb4 ARRAY)",
        "CAST(foo AS CHAR(4) BINARY ARRAY)",
        "CAST(foo AS CHAR(4) CHARACTER SET binary BINARY ARRAY)",
    ] {
        let expression = mysql().verified_expr(sql);
        let Expr::Convert {
            array,
            data_type,
            expr,
            styles,
            ..
        } = &expression
        else {
            panic!("the original character CAST receiver: {sql}");
        };
        assert!(*array);
        assert_eq!(
            data_type,
            &Some(DataType::Char(Some(CharacterLength::IntegerLength {
                length: 4,
                unit: None
            })))
        );
        assert_eq!(expr.as_ref(), &Expr::Identifier(Ident::new("foo")));
        assert!(styles.is_empty());
        assert!(expression.to_string().starts_with("CAST("));
        assert!(expression.to_string().ends_with(" ARRAY)"));
    }
    for sql in [
        "CONVERT(foo USING binary)",
        "CONVERT(foo, CHAR(4) CHARACTER SET binary)",
    ] {
        assert!(matches!(
            mysql().verified_expr(sql),
            Expr::Convert { array: false, .. }
        ));
    }
    for sql in ["CAST(foo AS CHAR(4) ARRAY)", "CAST(foo AS BINARY(4) ARRAY)"] {
        assert!(matches!(
            mysql().verified_expr(sql),
            Expr::Cast { array: true, .. }
        ));
    }
}

#[derive(Default)]
struct AsciiProgramSource {
    failure: std::cell::Cell<Option<MySqlSourceErrorKind>>,
}
impl MySqlSourceAdapter for AsciiProgramSource {
    fn client_charset(&self) -> &str {
        "ascii"
    }
    fn client_min_width(&self) -> u8 {
        1
    }
    fn lexical_unit(&self, input: &[u8]) -> Result<MySqlLexicalUnit, MySqlSourceError> {
        let byte = *input.first().ok_or("missing fixture byte")?;
        Ok(MySqlLexicalUnit {
            width: 1,
            expected_width: 1,
            state: 0,
            valid: byte.is_ascii(),
            ascii: byte.is_ascii(),
            space: byte.is_ascii_whitespace(),
            control: byte.is_ascii_control(),
            identifier: byte.is_ascii_alphanumeric() || byte == b'_',
        })
    }
    fn system_identifier(
        &self,
        bytes: &[u8],
        _: bool,
    ) -> Result<(String, SqlSourceAdmission), MySqlSourceError> {
        Ok((
            String::from_utf8(bytes.to_vec()).map_err(|_| "non-ASCII fixture identifier")?,
            self.admit(bytes.len())?,
        ))
    }
    fn system_text(
        &self,
        _: &MySqlText,
    ) -> Result<(String, SqlSourceAdmission), MySqlSourceError> {
        Err("these program fixtures have no system-text conversion".into())
    }
    fn admit(&self, _: usize) -> Result<SqlSourceAdmission, MySqlSourceError> {
        if let Some(kind) = self.failure.get() {
            return Err(MySqlSourceError {
                kind,
                message: "source admission refused".into(),
            });
        }
        Ok(SqlSourceAdmission::new(Arc::new(())))
    }
}

// These existing trigger inputs are ASCII. The standalone parser retains the
// PSM source; the product's PSM compiler owns action semantics and execution.
fn assert_mysql_trigger_source(sql: &str, action: &str, mut expected_header: CreateTrigger) {
    assert!(sql.is_ascii());
    let owner = SqlSourceOwner::adopt(
        sql.as_bytes().to_vec(),
        SqlSourceAdmission::new(Arc::new(())),
    );
    let dialect = MySqlDialect {};
    let adapter = AsciiProgramSource::default();
    let (parsed, program) = Parser::new(&dialect)
        .try_with_mysql_source(owner.occurrence(0..sql.len()).unwrap(), &adapter)
        .unwrap()
        .parse_next_mysql_source_with_program_body(|parser| {
            // Consume the original action through the same admitted cursor;
            // action syntax is checked by the Generic fixture above.
            while parser.peek_token().token != Token::EOF {
                parser.next_token();
            }
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert_eq!(program, Some(()));
    assert_eq!(parsed.source_occurrence.bytes().unwrap(), sql.as_bytes());
    assert!(Arc::ptr_eq(
        parsed.source_occurrence.owner().unwrap(),
        &owner
    ));
    assert_eq!(parsed.consumed_end, sql.len());
    let Statement::CreateTrigger(actual_header) = &parsed.statement else {
        unreachable!("Expected CREATE TRIGGER header");
    };
    let actual_body = actual_header.mysql_body.as_ref().unwrap();
    let source = actual_body.source.as_ref().unwrap();
    assert_eq!(source.bytes().unwrap(), action.as_bytes());
    assert_eq!(source.range(), sql.len() - action.len()..sql.len());
    assert!(Arc::ptr_eq(source.owner().unwrap(), &owner));
    let cpp = actual_body.cpp.as_ref().unwrap();
    assert!(cpp.start < cpp.end);
    assert!(cpp.end <= parsed.cpp.len());
    expected_header.mysql_body = Some(MySqlProgramBody {
        source: Some(source.clone()),
        cpp: Some(*cpp),
        definer: None,
        if_not_exists: false,
        deterministic: None,
        data_access: None,
        comment: None,
        ordering: None,
        parameter_type_options: vec![],
        return_type_options: None,
    });
    assert_eq!(parsed.statement, Statement::CreateTrigger(expected_header));
}

#[test]
fn parse_alter_table_rename_index() {
    for keyword in ["INDEX", "KEY"] {
        let sql = format!("ALTER TABLE `tab` RENAME {keyword} `old``index` TO `new``index`");
        let canonical = "ALTER TABLE `tab` RENAME INDEX `old``index` TO `new``index`";
        let statement = mysql().one_statement_parses_to(&sql, canonical);
        assert_matches!(alter_table_op_with_name(statement, "`tab`"),
            AlterTableOperation::RenameIndex { old_name, new_name }
                if old_name.value == "old`index" && new_name.value == "new`index"
                    && old_name.quote_style == Some('`') && new_name.quote_style == Some('`'));
        for ansi in [false, true] {
            for pipes in [false, true] {
                for no_backslash in [false, true] {
                    let dialect = MySqlDialect::with_options(ansi, pipes, no_backslash);
                    let statements = sqlparser::parser::Parser::parse_sql(&dialect, &sql).unwrap();
                    assert_eq!(statements.len(), 1);
                    assert_eq!(statements[0].to_string(), canonical);
                }
            }
        }
    }
    mysql().verified_stmt("ALTER TABLE tab RENAME COLUMN `INDEX` TO `KEY`");
    for sql in [
        "ALTER TABLE tab RENAME INDEX old_name new_name",
        "ALTER TABLE tab RENAME KEY old_name TO",
        "ALTER TABLE tab RENAME CONSTRAINT old_name TO new_name",
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(),
            "{sql}"
        );
    }
}

#[cfg(feature = "serde")]
#[test]
fn mysql_text_clone_storage_tracks_owned_single_segment_without_issuing_source() {
    use std::sync::Arc;
    let owner = SqlSourceOwner::adopt(
        b"_utf8mb4'a'".to_vec(),
        SqlSourceAdmission::new(Arc::new(())),
    );
    let original = MySqlText::from_occurrence(
        owner.occurrence(9..10).unwrap(),
        owner.occurrence(0..11).unwrap(),
        "utf8mb4".into(),
        '\'',
        Some("_utf8mb4".into()),
    )
    .unwrap();
    let clone = original.clone();
    assert_eq!(
        original.bytes().unwrap().as_ptr(),
        clone.bytes().unwrap().as_ptr()
    );
    assert_ne!(original.charset().as_ptr(), clone.charset().as_ptr());
    assert_eq!(original.clone_owned_storage_bytes(), Some(15));
    let decoded: MySqlText =
        serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
    assert!(
        decoded.bytes().is_err(),
        "decoding cannot issue the original Source"
    );
    // Decoding receives a shared segment vector, even for one segment. A
    // subsequent clone owns only its detached semantic byte, while the
    // original attached single-segment clone above owns its inline strings.
    let clone = decoded.clone();
    assert_eq!(decoded.segments().as_ptr(), clone.segments().as_ptr());
    assert_eq!(decoded.clone_owned_storage_bytes(), Some(1));
    assert!(decoded.detached_storage_bytes().unwrap().1 > 0);
}

#[cfg(feature = "serde")]
#[test]
fn mysql_received_adjacent_storage_requires_unique_custody_and_stays_detached() {
    use std::sync::Arc;
    let source = SqlSourceOwner::adopt(b"'a' 'b'".to_vec(), SqlSourceAdmission::new(Arc::new(())));
    let semantic = SqlSourceOwner::adopt(b"ab".to_vec(), SqlSourceAdmission::new(Arc::new(())));
    let original = MySqlText::from_segments(
        semantic.occurrence(0..2).unwrap(),
        vec![
            MySqlTextSegment::new(
                0..1,
                source.occurrence(0..3).unwrap(),
                "utf8mb4".into(),
                '\'',
                None,
            )
            .unwrap(),
            MySqlTextSegment::new(
                1..2,
                source.occurrence(4..7).unwrap(),
                "utf8mb4".into(),
                '\'',
                None,
            )
            .unwrap(),
        ],
        SqlSourceAdmission::new(Arc::new(())),
    )
    .unwrap();
    assert_eq!(original.clone_owned_storage_bytes(), Some(0));
    let mut decoded: MySqlText =
        serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
    assert!(decoded.validate_received_storage_admission().is_ok());
    assert!(decoded.detached_storage_bytes().unwrap().1 > 0);
    let clone = decoded.clone();
    assert_eq!(decoded.segments().as_ptr(), clone.segments().as_ptr());
    assert_eq!(clone.clone_owned_storage_bytes(), Some(2));
    assert!(decoded.validate_received_storage_admission().is_err());
    drop(clone);
    decoded
        .retain_received_storage_admission(SqlSourceAdmission::new(Arc::new(())))
        .unwrap();
    assert!(
        decoded.bytes().is_err(),
        "storage custody cannot reattach Source authority"
    );
    assert!(
        decoded.validate_received_storage_admission().is_err(),
        "custody is installed once"
    );
}

#[cfg(feature = "visitor")]
#[test]
fn mysql_nested_hint_storage_visitors_keep_bounded_types_and_semantic_frontiers() {
    use core::ops::ControlFlow;
    use std::sync::Arc;
    let source = SqlSourceOwner::adopt(b"/*+ */".to_vec(), SqlSourceAdmission::new(Arc::new(())));
    let query = || {
        let Statement::Query(query) =
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, "SELECT 1")
                .unwrap()
                .remove(0)
        else {
            unreachable!()
        };
        query
    };
    let mut nested = query();
    for _ in 0..8 {
        let mut next = query();
        let SetExpr::Select(select) = next.body.as_mut() else {
            unreachable!()
        };
        let mut name = String::with_capacity(4096);
        name.push_str("storage_only");
        select.optimizer_hints.push(OptimizerHint {
            prefix: String::new(),
            text: String::new(),
            // Deliberately inert typed metadata. Its AST storage must remain
            // traversable before any native grammar/Source authentication.
            style: OptimizerHintStyle::MySqlBoundSource {
                source: source.occurrence(0..6).unwrap(),
                text: source.occurrence(3..4).unwrap(),
                client_collation: 255,
                ansi_quotes: false,
                directives: Arc::new(vec![MySqlHintDirective::Variable(
                    name,
                    Expr::Subquery(nested),
                )]),
                resolve_conditions: false,
                syntax: Arc::new(vec![]),
                admission: None,
                unsupported: None,
            },
        });
        nested = next;
    }
    let SetExpr::Select(select) = nested.body.as_mut() else {
        unreachable!()
    };
    let style = &mut select.optimizer_hints[0].style;
    #[derive(Default)]
    struct Allocation<const CLONE: bool> {
        bytes: usize,
        semantic_queries: usize,
    }
    impl<const CLONE: bool> Visitor for Allocation<CLONE> {
        type Break = ();
        const VISIT_ALLOCATIONS: bool = true;
        const VISIT_CLONE_ALLOCATIONS: bool = CLONE;
        fn visit_allocation(&mut self, bytes: Option<usize>, shared: bool) -> ControlFlow<()> {
            assert!(
                shared,
                "nested immutable hint storage keeps its original shared owner"
            );
            self.bytes += bytes.unwrap();
            ControlFlow::Continue(())
        }
        fn pre_visit_query(&mut self, _: &Query) -> ControlFlow<()> {
            self.semantic_queries += 1;
            ControlFlow::Continue(())
        }
    }
    let mut resident = Allocation::<false>::default();
    let mut cloned = Allocation::<true>::default();
    assert!(Visit::visit(style, &mut resident).is_continue());
    assert!(Visit::visit(style, &mut cloned).is_continue());
    assert!(resident.bytes > cloned.bytes && cloned.bytes > 0);
    assert_eq!((resident.semantic_queries, cloned.semantic_queries), (0, 0));
    #[derive(Default)]
    struct Receiving {
        hints: usize,
        expressions: usize,
        semantic_queries: usize,
        stop: Option<usize>,
    }
    impl VisitorMut for Receiving {
        type Break = ();
        const VISIT_STORAGE_METADATA: bool = true;
        fn visit_optimizer_hint_storage(&mut self, _: &mut OptimizerHintStyle) -> ControlFlow<()> {
            self.hints += 1;
            if self.stop == Some(self.hints) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        }
        fn pre_visit_expr(&mut self, _: &mut Expr) -> ControlFlow<()> {
            self.expressions += 1;
            ControlFlow::Continue(())
        }
        fn pre_visit_query(&mut self, _: &mut Query) -> ControlFlow<()> {
            self.semantic_queries += 1;
            ControlFlow::Continue(())
        }
    }
    let mut receiving = Receiving::default();
    assert!(VisitMut::visit(style, &mut receiving).is_continue());
    assert_eq!(receiving.hints, 8);
    assert!(receiving.expressions >= 8);
    assert_eq!(receiving.semantic_queries, 0);
    let mut stopped = Receiving {
        stop: Some(3),
        ..Default::default()
    };
    assert!(VisitMut::visit(style, &mut stopped).is_break());
    assert_eq!((stopped.hints, stopped.semantic_queries), (3, 0));
}


#[test]
fn custom_and_temporal_type_formatters_keep_all_original_separator_positions() {
    for modifiers in [vec![], vec!["4".to_owned()], vec!["first".to_owned(), "second".to_owned()]] {
        let expected = if modifiers.is_empty() { "YEAR".to_owned() }
            else { format!("YEAR({})", modifiers.join(", ")) };
        let value = DataType::Custom(ObjectName::from(vec![Ident::new("YEAR")]), modifiers);
        assert_eq!(value.to_string(), expected);
    }
    let modifier = format!("{}4", "0".repeat(4096));
    assert_eq!(DataType::Custom(ObjectName::from(vec![Ident::new("YEAR")]), vec![modifier.clone()])
        .to_string(), format!("YEAR({modifier})"));
    for (timezone, suffix) in [
        (TimezoneInfo::None, ""),
        (TimezoneInfo::WithTimeZone, " WITH TIME ZONE"),
        (TimezoneInfo::WithoutTimeZone, " WITHOUT TIME ZONE"),
        (TimezoneInfo::Tz, "TZ"),
    ] {
        for precision in [None, Some(6)] {
            for name in ["TIME", "TIMESTAMP"] {
                let value = if name == "TIME" { DataType::Time(precision, timezone) }
                    else { DataType::Timestamp(precision, timezone) };
                let precision = precision.map(|n| format!("({n})")).unwrap_or_default();
                let expected = if timezone == TimezoneInfo::Tz {
                    format!("{name}{suffix}{precision}")
                } else { format!("{name}{precision}{suffix}") };
                assert_eq!(value.to_string(), expected);
            }
        }
    }
}


#[test]
fn group_concat_separator_uses_text_string_grammar_without_changing_generic_values() {
    use sqlparser::parser::Parser;
    for separator in ["'|'", "''", "X'FF'", "0xFF", "B'11111111'", "X'00FF'"] {
        let sql = format!("SELECT GROUP_CONCAT(v ORDER BY v SEPARATOR {separator}) FROM t");
        let parsed = Parser::parse_sql(&MySqlDialect {}, &sql).unwrap();
        let Statement::Query(query) = &parsed[0] else { panic!("SELECT") };
        let SetExpr::Select(select) = query.body.as_ref() else { panic!("SELECT") };
        let SelectItem::UnnamedExpr(Expr::Function(function)) = &select.projection[0] else {
            panic!("original aggregate")
        };
        let FunctionArguments::List(arguments) = &function.args else { panic!("args") };
        assert!(matches!(arguments.clauses.as_slice(),
            [FunctionArgumentClause::OrderBy(_), FunctionArgumentClause::Separator(_)]),
            "{sql}");
    }
    for separator in ["NULL", "?", "_binary'|'", "CONCAT('|','')"] {
        let sql = format!("SELECT GROUP_CONCAT(v SEPARATOR {separator}) FROM t");
        assert!(Parser::parse_sql(&MySqlDialect {}, &sql).is_err(), "{sql}");
    }
    // Generic's value grammar remains independent of native text_string.
    for separator in ["NULL", "?"] {
        let sql = format!("SELECT GROUP_CONCAT(v SEPARATOR {separator}) FROM t");
        assert!(Parser::parse_sql(&GenericDialect {}, &sql).is_ok(), "{sql}");
    }
}


#[test]
fn mysql_alter_engine_is_one_ordered_existing_option_with_native_value_grammar() {
    for (sql, expected) in [
        ("ALTER TABLE engines ENGINE=InnoDB", "InnoDB"),
        ("ALTER TABLE engines ENGINE InnoDB", "InnoDB"),
        ("ALTER TABLE engines ENGINE='InnoDB'", "InnoDB"),
        ("ALTER TABLE engines ENGINE \"InnoDB\"", "InnoDB"),
        ("ALTER TABLE engines ENGINE=`InnoDB`", "InnoDB"),
    ] {
        let parsed = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).unwrap();
        let Statement::AlterTable(table) = &parsed[0] else {
            panic!("ALTER TABLE");
        };
        let [
            AlterTableOperation::SetOptionsParens {
                options: AlterTableSetOperation::Options(options),
            },
        ] = table.operations.as_slice()
        else {
            panic!("one original ENGINE option");
        };
        let [SqlOption::KeyValue { key, value }] = options.as_slice() else {
            panic!("same option");
        };
        assert_eq!(key.value, "ENGINE");
        match value {
            Expr::Identifier(value) => assert_eq!(value.value, expected),
            Expr::Value(ValueWithSpan {
                value: Value::SingleQuotedString(value) | Value::DoubleQuotedString(value),
                ..
            }) => assert_eq!(value, expected),
            _ => panic!("original name/string, not executable expression: {value:?}"),
        }
        assert!(
            sqlparser::parser::Parser::parse_sql(&GenericDialect {}, sql).is_err(),
            "Generic grammar unchanged: {sql}"
        );
    }
    let statements = sqlparser::parser::Parser::parse_sql(
        &MySqlDialect {},
        "ALTER TABLE engines ENGINE=InnoDB,SECONDARY_ENGINE_ATTRIBUTE='{}',ADD COLUMN v INT",
    )
    .unwrap();
    let Statement::AlterTable(table) = &statements[0] else {
        panic!("ALTER TABLE");
    };
    assert!(matches!(
        &table.operations[0],
        AlterTableOperation::SetOptionsParens {
            options: AlterTableSetOperation::Options(_)
        }
    ));
    assert!(matches!(
        &table.operations[1],
        AlterTableOperation::SetOptionsParens {
            options: AlterTableSetOperation::MySqlEngineAttribute { .. }
        }
    ));
    assert!(matches!(
        &table.operations[2],
        AlterTableOperation::AddColumn { .. }
    ));
    for sql in [
        "ALTER TABLE engines ENGINE=1",
        "ALTER TABLE engines ENGINE=INNODB()",
        "ALTER TABLE engines ENGINE=@name",
        "ALTER TABLE engines ENGINE=_latin1'InnoDB'",
        "ALTER TABLE engines ENGINE='InnoDB' 'extra'",
        "ALTER TABLE engines ENGINE=InnoDB+1",
        "ALTER TABLE engines ENGINE=InnoDB.EXTRA",
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(),
            "engine_name is not an expression: {sql}"
        );
    }
}

#[test]
fn native_separator_and_engine_capabilities_follow_session_options_not_type_identity() {
    use sqlparser::dialect::{Dialect, PostgreSqlDialect};
    use sqlparser::parser::Parser;
    assert!(MySqlDialect {}.supports_text_string_separator());
    assert!(MySqlDialect {}.supports_alter_table_engine_option());
    assert!(!GenericDialect {}.supports_text_string_separator());
    assert!(!GenericDialect {}.supports_alter_table_engine_option());
    assert!(!PostgreSqlDialect {}.supports_text_string_separator());
    assert!(!PostgreSqlDialect {}.supports_alter_table_engine_option());
    for ansi_quotes in [false, true] {
        for pipes_as_concat in [false, true] {
            for no_backslash_escapes in [false, true] {
                let dialect =
                    MySqlDialect::with_options(ansi_quotes, pipes_as_concat, no_backslash_escapes);
                assert!(dialect.supports_text_string_separator());
                assert!(dialect.supports_alter_table_engine_option());
                for sql in [
                    "SELECT GROUP_CONCAT(v SEPARATOR X'FF') FROM t",
                    "ALTER TABLE t ENGINE=InnoDB",
                ] {
                    assert!(Parser::parse_sql(&dialect, sql).is_ok(), "{sql}");
                }
                assert!(Parser::parse_sql(
                    &dialect,
                    "SELECT GROUP_CONCAT(v SEPARATOR NULL) FROM t",
                )
                .is_err());
            }
        }
    }
    // The wrapper advertises MySQL's existing grammar identity but leaves
    // these two independent capabilities at their default false values.
    #[derive(Debug)]
    struct WithoutNativeTextOrEngine;
    impl Dialect for WithoutNativeTextOrEngine {
        fn dialect(&self) -> std::any::TypeId {
            std::any::TypeId::of::<MySqlDialect>()
        }
        fn is_identifier_start(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_start(ch)
        }
        fn is_identifier_part(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_part(ch)
        }
    }
    let disabled = WithoutNativeTextOrEngine;
    assert!(!disabled.supports_text_string_separator());
    assert!(!disabled.supports_alter_table_engine_option());
    assert!(Parser::parse_sql(&disabled, "SELECT GROUP_CONCAT(v SEPARATOR NULL) FROM t",).is_ok());
    assert!(Parser::parse_sql(&disabled, "ALTER TABLE t ENGINE=InnoDB").is_err());
}

#[test]
fn separator_and_engine_capabilities_enable_only_their_own_non_mysql_grammar() {
    use sqlparser::dialect::Dialect;
    use sqlparser::parser::Parser;
    #[derive(Debug)]
    struct CapabilityDialect {
        text_separator: bool,
        engine_option: bool,
    }
    impl Dialect for CapabilityDialect {
        fn is_identifier_start(&self, ch: char) -> bool {
            GenericDialect {}.is_identifier_start(ch)
        }
        fn is_identifier_part(&self, ch: char) -> bool {
            GenericDialect {}.is_identifier_part(ch)
        }
        fn supports_text_string_separator(&self) -> bool {
            self.text_separator
        }
        fn supports_alter_table_engine_option(&self) -> bool {
            self.engine_option
        }
    }
    for text_separator in [false, true] {
        for engine_option in [false, true] {
            let dialect = CapabilityDialect {
                text_separator,
                engine_option,
            };
            assert_ne!(dialect.dialect(), MySqlDialect {}.dialect());
            assert_ne!(dialect.dialect(), GenericDialect {}.dialect());
            assert_eq!(
                Parser::parse_sql(&dialect, "SELECT GROUP_CONCAT(v SEPARATOR X'FF') FROM t")
                    .is_ok(),
                text_separator,
            );
            assert_eq!(
                Parser::parse_sql(&dialect, "ALTER TABLE t ENGINE=InnoDB").is_ok(),
                engine_option,
            );
            assert!(Parser::parse_sql(&dialect, "SELECT 1").is_ok());
            assert!(
                Parser::parse_sql(&dialect, "SELECT GROUP_CONCAT(v SEPARATOR NULL) FROM t")
                    .is_err()
            );
            assert!(
                Parser::parse_sql(&dialect, "ALTER TABLE t RENAME INDEX old_name TO new_name")
                    .is_err()
            );
        }
    }
}


#[test]
fn mysql_parenthesized_values_insert_preserves_the_original_query_primary() {
    for (sql, columns, depth, replace) in [
        ("INSERT INTO t (VALUES ROW(7))", 0, 1, false),
        ("INSERT INTO t ((VALUES ROW(7)))", 0, 2, false),
        ("INSERT INTO t (a) (VALUES ROW(7))", 1, 1, false),
        ("REPLACE INTO t (VALUES ROW(7))", 0, 1, true),
    ] {
        let statement = mysql().verified_stmt(sql);
        let Statement::Insert(insert) = statement else {
            panic!("the original INSERT constructor: {sql}")
        };
        assert_eq!(insert.columns.len(), columns, "{sql}");
        assert_eq!(insert.replace_into, replace, "{sql}");
        let mut query = insert.source.as_ref().unwrap();
        for _ in 0..depth {
            let SetExpr::Query(child) = query.body.as_ref() else {
                panic!("the original parenthesized query primary: {sql}")
            };
            query = child;
        }
        let SetExpr::Values(values) = query.body.as_ref() else {
            panic!("the original explicit VALUES constructor: {sql}")
        };
        assert!(values.explicit_row);
        assert_eq!(values.rows.len(), 1);
        assert_eq!(values.rows[0].content.len(), 1);
        assert!(matches!(&values.rows[0].content[0],
            Expr::Value(ValueWithSpan { value: Value::Number(value, false), .. })
                if value.to_string() == "7"));
    }
}

#[test]
fn mysql_parenthesized_values_insert_keeps_column_and_lexical_boundaries() {
    use sqlparser::dialect::Dialect;
    use sqlparser::parser::Parser;
    for ansi_quotes in [false, true] {
        for pipes_as_concat in [false, true] {
            for no_backslash_escapes in [false, true] {
                let dialect = MySqlDialect::with_options(
                    ansi_quotes,
                    pipes_as_concat,
                    no_backslash_escapes,
                );
                assert!(dialect.supports_parenthesized_values_in_insert());
                for sql in [
                    "INSERT INTO t (VALUES ROW(?))",
                    "INSERT INTO t ((VALUES ROW(7)))",
                    "INSERT INTO t ( /* source */ VALUES /* constructor */ ROW(7))",
                    "REPLACE INTO t (VALUES ROW(7))",
                ] {
                    let parsed = Parser::parse_sql(&dialect, sql).unwrap();
                    assert!(matches!(&parsed[0], Statement::Insert(insert)
                        if insert.columns.is_empty()
                        && matches!(insert.source.as_ref().unwrap().body.as_ref(), SetExpr::Query(_))),
                        "{sql}");
                }
                for sql in [
                    "INSERT INTO t (VALUES) VALUES ROW(7)",
                    "INSERT INTO t (`VALUES`) VALUES ROW(7)",
                    "INSERT INTO t (`VALUES`) (VALUES ROW(7))",
                ] {
                    let parsed = Parser::parse_sql(&dialect, sql).unwrap();
                    let Statement::Insert(insert) = &parsed[0] else {
                        panic!("the original target column list: {sql}")
                    };
                    assert!(matches!(insert.columns.as_slice(), [Expr::Identifier(column)]
                        if column.value == "VALUES"), "{sql}");
                }
                for sql in [
                    "INSERT INTO t (`VALUES` ROW(7))",
                    "INSERT INTO t (VALUES `ROW`(7))",
                ] {
                    assert!(Parser::parse_sql(&dialect, sql).is_err(), "{sql}");
                }
            }
        }
    }
}

#[test]
fn parenthesized_values_insert_is_a_capability_not_mysql_type_identity() {
    use sqlparser::dialect::{Dialect, PostgreSqlDialect};
    use sqlparser::parser::Parser;

    #[derive(Debug)]
    struct MySqlIdentityWithoutParenthesizedValues;
    impl Dialect for MySqlIdentityWithoutParenthesizedValues {
        fn dialect(&self) -> std::any::TypeId {
            MySqlDialect {}.dialect()
        }
        fn is_identifier_start(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_start(ch)
        }
        fn is_identifier_part(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_part(ch)
        }
    }
    #[derive(Debug)]
    struct ParenthesizedValuesWithoutMySqlIdentity;
    impl Dialect for ParenthesizedValuesWithoutMySqlIdentity {
        fn is_identifier_start(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_start(ch)
        }
        fn is_identifier_part(&self, ch: char) -> bool {
            MySqlDialect {}.is_identifier_part(ch)
        }
        fn supports_parenthesized_values_in_insert(&self) -> bool {
            true
        }
    }
    let sql = "INSERT INTO t (VALUES ROW(7))";
    let disabled = MySqlIdentityWithoutParenthesizedValues;
    assert_eq!(disabled.dialect(), MySqlDialect {}.dialect());
    assert!(!disabled.supports_parenthesized_values_in_insert());
    assert!(Parser::parse_sql(&disabled, sql).is_err());
    let enabled = ParenthesizedValuesWithoutMySqlIdentity;
    assert_ne!(enabled.dialect(), MySqlDialect {}.dialect());
    assert!(Parser::parse_sql(&enabled, sql).is_ok());
    assert!(!GenericDialect {}.supports_parenthesized_values_in_insert());
    assert!(Parser::parse_sql(&GenericDialect {}, sql).is_err());
    assert!(!PostgreSqlDialect {}.supports_parenthesized_values_in_insert());
    assert!(Parser::parse_sql(&PostgreSqlDialect {}, sql).is_ok());
}


#[test]
fn mysql_lock_tables_retain_original_qualified_parts_and_quoted_boundaries() {
    for ansi_quotes in [false, true] {
        for pipes_as_concat in [false, true] {
            for no_backslash_escapes in [false, true] {
                let dialect = MySqlDialect::with_options(ansi_quotes, pipes_as_concat, no_backslash_escapes);
                let sql = "LOCK TABLES `archive`.`v.1` AS r READ LOCAL, archive.customer LOW_PRIORITY WRITE";
                let statements = sqlparser::parser::Parser::parse_sql(&dialect, sql).unwrap();
                assert_eq!(statements[0].to_string(), sql);
                let Statement::LockTables { tables } = &statements[0] else { panic!("LOCK TABLES") };
                assert_eq!(tables.len(), 2);
                let parts = &tables[0].table.0;
                assert_eq!(parts.len(), 2);
                for (part, expected) in parts.iter().zip(["archive", "v.1"]) {
                    let ident = part.as_ident().unwrap();
                    assert_eq!(ident.value, expected);
                    assert_eq!(ident.quote_style, Some('`'));
                    assert_ne!(ident.span, Span::empty());
                }
                assert_eq!(tables[0].alias.as_ref().unwrap().value, "r");
                assert_eq!(tables[0].lock_type, LockTableType::Read { local: true });
                assert_eq!(tables[1].lock_type, LockTableType::Write { low_priority: true });
                for literal in ["a.b", "__uni5db_mysql_lock_qualified_6462_74"] {
                    let sql = format!("LOCK TABLES `{literal}` READ");
                    let statements = sqlparser::parser::Parser::parse_sql(&dialect, &sql).unwrap();
                    let Statement::LockTables { tables } = &statements[0] else { panic!("LOCK TABLES") };
                    assert_eq!(tables[0].table.0.len(), 1);
                    assert_eq!(tables[0].table.0[0].as_ident().unwrap().value, literal);
                    assert_eq!(statements[0].to_string(), sql);
                }
                if ansi_quotes {
                    let sql = "LOCK TABLES \"archive\".\"v.1\" READ";
                    let statement = sqlparser::parser::Parser::parse_sql(&dialect, sql).unwrap();
                    assert_eq!(statement[0].to_string(), sql);
                }
            }
        }
    }
}

#[test]
fn mysql_lock_tables_reject_extra_parts_without_creating_query_relations() {
    for sql in [
        "LOCK TABLES a.b.c READ", "LOCK TABLES a..b READ", "LOCK TABLES .a READ",
        "LOCK TABLES a. READ", "LOCK TABLES @name READ", "LOCK TABLES a READ, b.c.d WRITE",
    ] {
        assert!(sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(), "{sql}");
    }
    let statement = mysql().verified_stmt("LOCK TABLES db.t AS a READ LOCAL, `db`.`other` LOW_PRIORITY WRITE");
    assert!(matches!(&statement, Statement::LockTables { .. }));
    #[cfg(feature = "serde")]
    assert_eq!(serde_json::from_str::<Statement>(&serde_json::to_string(&statement).unwrap()).unwrap(), statement);
    #[cfg(feature = "visitor")]
    {
        let mut relations = 0;
        let _ = sqlparser::ast::visit_relations(&statement, |_| {
            relations += 1;
            std::ops::ControlFlow::<()>::Continue(())
        });
        assert_eq!(relations, 0, "LOCK names do not issue query relation or ACL facts");
    }
    let pg = sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::PostgreSqlDialect {},
        "LOCK TABLE ONLY public.t IN SHARE MODE NOWAIT").unwrap();
    assert!(matches!(pg[0], Statement::Lock(_)));
}

#[test]
fn mysql_trailing_into_reuses_file_destination_after_order_limit_and_locks() {
    let destination = "INTO OUTFILE '/tmp/stack.dot' FIELDS ESCAPED BY '' LINES TERMINATED BY ''";
    for ansi_quotes in [false, true] {
        for pipes_as_concat in [false, true] {
            for no_backslash_escapes in [false, true] {
                let dialect =
                    MySqlDialect::with_options(ansi_quotes, pipes_as_concat, no_backslash_escapes);
                for (sql, limited, locked) in [
                    (
                        format!("SELECT event FROM tmp_events ORDER BY event_id {destination}"),
                        false,
                        false,
                    ),
                    (
                        format!(
                            "SELECT event FROM tmp_events ORDER BY event_id LIMIT 2 {destination}"
                        ),
                        true,
                        false,
                    ),
                    (
                        format!(
                            "SELECT event FROM tmp_events ORDER BY event_id LIMIT 2 {destination} FOR UPDATE"
                        ),
                        true,
                        true,
                    ),
                    (
                        format!(
                            "SELECT event FROM tmp_events ORDER BY event_id LIMIT 2 FOR UPDATE {destination}"
                        ),
                        true,
                        true,
                    ),
                    (
                        format!("SELECT event {destination} FROM tmp_events ORDER BY event_id"),
                        false,
                        false,
                    ),
                    (
                        format!("SELECT event FROM tmp_events {destination} ORDER BY event_id"),
                        false,
                        false,
                    ),
                ] {
                    let statements = sqlparser::parser::Parser::parse_sql(&dialect, &sql)
                        .unwrap_or_else(|error| panic!("{sql}: {error}"));
                    let Statement::Query(query) = &statements[0] else {
                        panic!("expected query");
                    };
                    assert!(query.order_by.is_some(), "{sql}");
                    assert_eq!(query.limit_clause.is_some(), limited, "{sql}");
                    assert_eq!(!query.locks.is_empty(), locked, "{sql}");
                    let SetExpr::Select(select) = query.body.as_ref() else {
                        panic!("expected SELECT body");
                    };
                    let SelectIntoTarget::File(file) = &select.into.as_ref().unwrap().target else {
                        panic!("expected same existing file destination");
                    };
                    assert_eq!(file.path, "/tmp/stack.dot");
                    assert_eq!(file.fields_escaped_by.as_deref(), Some(""));
                    assert_eq!(file.lines_terminated_by.as_deref(), Some(""));
                    let rendered = statements[0].to_string();
                    let reparsed =
                        sqlparser::parser::Parser::parse_sql(&dialect, &rendered).unwrap();
                    assert_eq!(reparsed[0].to_string(), rendered);
                }
            }
        }
    }
    let default_mysql = mysql().one_statement_parses_to(
        "SELECT event FROM tmp_events ORDER BY event_id INTO OUTFILE '/tmp/stack.dot'",
        "SELECT event INTO OUTFILE '/tmp/stack.dot' FROM tmp_events ORDER BY event_id",
    );
    assert!(matches!(default_mysql, Statement::Query(_)));
}

#[test]
fn mysql_trailing_into_rejects_duplicate_or_unsupported_query_destinations() {
    for sql in [
        "SELECT event INTO OUTFILE '/tmp/a' FROM tmp_events ORDER BY event_id INTO OUTFILE '/tmp/b'",
        "SELECT event FROM tmp_events ORDER BY event_id INTO OUTFILE '/tmp/a' INTO OUTFILE '/tmp/b'",
        "SELECT event FROM tmp_events ORDER BY event_id FOR UPDATE INTO OUTFILE '/tmp/a' FOR SHARE",
        "SELECT event FROM tmp_events UNION SELECT event FROM tmp_events ORDER BY event_id INTO OUTFILE '/tmp/a'",
    ] {
        assert!(
            sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, sql).is_err(),
            "{sql}"
        );
    }
    let trailing = "SELECT event FROM tmp_events ORDER BY event_id INTO OUTFILE '/tmp/stack.dot'";
    assert!(sqlparser::parser::Parser::parse_sql(&GenericDialect {}, trailing).is_err());
    assert!(
        sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::PostgreSqlDialect {}, trailing,)
            .is_err()
    );
}

#[test]
fn parse_mysql_update_table_reference_list() {
    mysql().one_statement_parses_to(
        "UPDATE h, matches_rows AS m SET h.n = h.n + 1, m.v = m.v + 1 WHERE h.v = m.v",
        "UPDATE h CROSS JOIN matches_rows AS m SET h.n = h.n + 1, m.v = m.v + 1 WHERE h.v = m.v",
    );
    mysql().one_statement_parses_to(
        "UPDATE a, b JOIN c ON b.id = c.id SET a.n = c.n",
        "UPDATE a CROSS JOIN (b JOIN c ON b.id = c.id) SET a.n = c.n",
    );
}

#[test]
fn saved_program_preserves_source_failure_before_callback_diagnostic() {
    let dialect = MySqlDialect {};
    for failure in [
        Some(MySqlSourceErrorKind::ResourceExhausted),
        Some(MySqlSourceErrorKind::Cancelled),
        Some(MySqlSourceErrorKind::DeadlineExceeded),
        None,
    ] {
        let adapter = AsciiProgramSource::default();
        let sql = b"BEGIN DO 1; END";
        let owner = SqlSourceOwner::adopt(sql.to_vec(), SqlSourceAdmission::new(Arc::new(())));
        let parser = Parser::new(&dialect)
            .try_with_mysql_source(owner.occurrence(0..sql.len()).unwrap(), &adapter)
            .unwrap();
        let result = parser.parse_mysql_source_program("ascii", "ascii", |parser| {
            adapter.failure.set(failure);
            while parser.peek_token().token != Token::EOF {
                parser.next_token();
            }
            Err::<(), _>(ParserError::ParserError("body rejected".into()))
        });
        let error = result.err().expect("callback rejected the body");
        match failure {
            Some(MySqlSourceErrorKind::ResourceExhausted) => {
                assert_matches!(error, ParserError::ResourceExhausted(_))
            }
            Some(MySqlSourceErrorKind::Cancelled) => assert_eq!(error, ParserError::Cancelled),
            Some(MySqlSourceErrorKind::DeadlineExceeded) => {
                assert_eq!(error, ParserError::DeadlineExceeded)
            }
            None => assert_eq!(error, ParserError::ParserError("body rejected".into())),
            _ => unreachable!(),
        }
    }
}

#[test]
fn mysql_account_hosts_use_contiguous_lexemes() {
    for account in ["'test_grant'@127.0.0.1", "u@127.0.0.1", "'u'@my.host.com", "u@localhost"] {
        for prefix in [
            "REVOKE SELECT ON client_test_db.test_grant FROM",
            "GRANT INSERT, UPDATE, SELECT ON client_test_db.test_grant TO",
        ] {
            let sql = format!("{prefix} {account}");
            let parsed = sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, &sql).unwrap();
            assert!(parsed[0].to_string().ends_with(account), "{sql}");
        }
    }
    for account in ["u@@hostname", "'u'@@hostname", "u@ 127.0.0.1", "u@127. 0.0.1", "'u'@my .host", "u@my./**/host"] {
        let sql = format!("GRANT SELECT ON db.t TO {account}");
        assert!(sqlparser::parser::Parser::parse_sql(&MySqlDialect {}, &sql).is_err(), "{sql}");
    }
}

#[test]
fn mysql_table_maintenance_targets() {
    mysql().verified_stmt("ALTER TABLE t1 ORDER BY t1.id, c DESC");
    mysql().one_statement_parses_to("FLUSH TABLE t1, db.t2", "FLUSH TABLES t1, db.t2");
    mysql().verified_stmt("FLUSH TABLES WITH READ LOCK");
}

#[test]
fn mysql_signed_numeric_column_options() {
    for ty in [
        "DECIMAL(10,5)",
        "DEC(7,3)",
        "NUMERIC(8,2)",
        "FIXED(6,1)",
        "FLOAT",
        "DOUBLE",
        "DOUBLE PRECISION",
        "REAL",
        "BIGINT",
    ] {
        let signed = format!("CREATE TABLE t (n {ty} SIGNED NOT NULL)");
        let ordinary = format!("CREATE TABLE t (n {ty} NOT NULL)");
        assert_eq!(
            mysql().parse_sql_statements(&signed).unwrap()[0].to_string(),
            mysql().parse_sql_statements(&ordinary).unwrap()[0].to_string(),
        );
    }
}

#[test]
fn mysql_nested_join_and_type_options() {
    for query in [
        "SELECT t1.*, t2.* FROM { oj t2 LEFT OUTER JOIN t1 ON (t1.a=t2.a) }",
        "SELECT * FROM t1 JOIN (t3, t4) ON t1.a=t4.a",
        "SELECT * FROM t1 JOIN (t2, t3 LEFT JOIN t4 ON t3.a=t4.a) ON t1.a=t2.a",
        "SELECT WEIGHT_STRING('abc', 1, 2, 0xC0), WEIGHT_STRING(0xC0)",
        "SELECT WEIGHT_STRING('a' AS CHAR(4) LEVEL 1-2), WEIGHT_STRING('b' AS BINARY(1))",
        "CREATE TABLE t(c REAL(1,0), d DOUBLE(2,0), f FLOAT(3,0), n NUMERIC(0,0))",
        "SET character_set_database = sjis",
    ] {
        mysql().parse_sql_statements(query).unwrap();
    }
    mysql().one_statement_parses_to(
        "CREATE DATABASE db DEFAULT CHARACTER SET latin1 CHARACTER SET latin2",
        "CREATE DATABASE db DEFAULT CHARACTER SET latin2",
    );
}

#[test]
fn mysql_serial_column_expands_type_and_constraints() {
    mysql().one_statement_parses_to(
        "CREATE TABLE t (id SERIAL)",
        "CREATE TABLE t (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT UNIQUE)",
    );
}

#[test]
fn mysql_quoted_engine_and_nested_scalar_set_operation() {
    mysql().one_statement_parses_to("CREATE TABLE t (n INT) ENGINE='HEAP'", "CREATE TABLE t (n INT) ENGINE = HEAP");
    mysql().verified_stmt("SELECT 3 > ((SELECT COUNT(a) FROM t GROUP BY a LIMIT 2) INTERSECT ALL SELECT 1)");
    mysql().verified_stmt("SELECT ((SELECT 1) + 2)");
}
