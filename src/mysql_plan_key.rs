//! Statement identity and parameter candidates collected from the native MySQL cursor.

use super::*;
use core::{mem::size_of, ops::Range};
#[cfg(not(feature = "std"))]
use alloc::sync::Weak;
#[cfg(feature = "std")]
use std::sync::Weak;

const MAX_TOKENS_BYTES: usize = 32 * 1024;
const MAX_LITERALS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Integer magnitude class before surrounding unary operators are applied.
pub enum MySqlPlanInteger {
    /// Fits in a signed 32-bit integer.
    Int,
    /// Needs a signed 64-bit integer.
    Long,
    /// Needs an unsigned 64-bit integer.
    UnsignedLong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// The explicit type prefix of a temporal literal.
pub enum MySqlPlanTemporal {
    /// DATE prefix.
    Date,
    /// TIME prefix.
    Time,
    /// TIMESTAMP prefix.
    Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Native byte domain and MySQL collation facts of a text slot.
pub struct MySqlPlanTextType {
    /// Encoding in which the lexer read this literal.
    pub source_charset: &'static str,
    /// Declared charset name, or N for the national character set.
    pub introducer: Option<&'static str>,
    /// Explicit collation, introduced charset default, or connection collation.
    pub collation: &'static str,
    /// Whether the collation came from an explicit COLLATE clause.
    pub explicit_collation: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Lexically observed characteristics of a candidate parameter slot.
pub enum MySqlPlanLiteralType {
    /// Exact integer in a native magnitude class.
    Integer(MySqlPlanInteger),
    /// Exact decimal, including integers wider than unsigned BIGINT.
    Decimal {
        /// Digits present in the source mantissa.
        precision: usize,
        /// Digits to the right of the decimal separator.
        scale: usize,
    },
    /// Exponent notation with an approximate numeric carrier.
    Approximate,
    /// String literal and its character domain.
    Text {
        /// Source and effective collation facts.
        domain: MySqlPlanTextType,
        /// Semantic byte length emitted by the tokenizer.
        bytes: usize,
    },
    /// Hexadecimal or bit syntax with its original lexical role.
    Binary {
        /// Hex/bit and quoted/unquoted production.
        kind: MySqlHexLiteralKind,
        /// Digit count in the native token.
        digits: usize,
    },
    /// Explicitly typed temporal text.
    Temporal(MySqlPlanTemporal),
    /// NULL in expression position.
    Null,
}

/// The syntax part of a cache key. Schema, authorization and session identity
/// are supplied separately by the cache. Source ranges are outside equality.
#[derive(PartialEq, Eq, Hash)]
pub struct MySqlPlanKey {
    /// SHA-256 of the complete canonical PFS token payload.
    pub digest: [u8; 32],
    /// Candidate slot types in source order.
    pub literal_types: Vec<MySqlPlanLiteralType>,
    // Framed original bytes for the fixed literal markers in shape.
    fixed_literals: Vec<u8>,
    // PFS folds lists and unary signs. The framed non-trivia token sequence
    // retains those distinctions and the placement of each literal marker.
    shape: Vec<u8>,
}

impl fmt::Debug for MySqlPlanKey {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("MySqlPlanKey")
            .field("literal_types", &self.literal_types)
            .finish_non_exhaustive()
    }
}

/// Result of scanning one statement. Ranges are absolute offsets into the
/// admitted original source. Their order matches `key.literal_types`.
#[derive(Debug)]
pub struct MySqlPlanKeyScan {
    /// The comparable part of the scan result.
    pub key: MySqlPlanKey,
    /// Original bytes of each slot in source order.
    pub literal_ranges: Vec<Range<usize>>,
    literal_spans: Vec<Span>,
    source: Weak<SqlSourceOwner>,
    delimiter: Option<usize>,
    _admission: [Option<SqlSourceAdmission>; 6],
}

impl MySqlPlanKeyScan {
    /// Pairs each candidate's original range with its type.
    pub fn slots(&self) -> impl Iterator<Item = (&Range<usize>, &MySqlPlanLiteralType)> {
        self.literal_ranges.iter().zip(&self.key.literal_types)
    }

    /// Match the parser's original token occurrence, including its end.
    pub fn slot_at(&self, span: Span) -> Option<usize> {
        let mut slots = self.literal_spans.iter().enumerate()
            .filter_map(|(ordinal, original)| (*original == span).then_some(ordinal));
        let ordinal = slots.next()?;
        slots.next().is_none().then_some(ordinal)
    }

    /// Borrow the same byte occurrence after its character Item was bound.
    pub fn slot_for_source(&self, source: &SqlSourceOccurrence) -> Option<usize> {
        if !Weak::ptr_eq(&self.source, &Arc::downgrade(source.owner()?)) {
            return None;
        }
        let range = source.range();
        let mut matches = self.literal_ranges.iter().enumerate()
            .filter_map(|(ordinal, slot)| (*slot == range).then_some(ordinal));
        let ordinal = matches.next()?;
        matches.next().is_none().then_some(ordinal)
    }

    /// Whether the lexical delimiter agrees with the parser's statement end.
    pub fn covers_statement(&self, source: &SqlSourceOccurrence) -> bool {
        self.delimiter
            .is_none_or(|offset| offset == source.range().end)
    }

    /// Original bytes of the fixed literals in token order.
    pub fn fixed_literals(&self) -> impl Iterator<Item = &[u8]> {
        let mut bytes = self.key.fixed_literals.as_slice();
        core::iter::from_fn(move || {
            let length = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
            let (value, remaining) = bytes[4..].split_at_checked(length)?;
            bytes = remaining;
            Some(value)
        })
    }
}

// Each vector owns its latest capacity admission. Growing admits both the
// new buffer and the still-live old buffer until allocation has succeeded.
struct AdmittedVec<T> {
    values: Vec<T>,
    admission: Option<SqlSourceAdmission>,
}

impl<T> Default for AdmittedVec<T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            admission: None,
        }
    }
}

impl<T> AdmittedVec<T> {
    fn reserve(
        &mut self,
        amount: usize,
        max: usize,
        adapter: &dyn MySqlSourceAdapter,
    ) -> Option<()> {
        let needed = self.values.len().checked_add(amount)?;
        if needed > max {
            return None;
        }
        if needed > self.values.capacity() {
            let capacity = needed.next_power_of_two().min(max);
            let admission = adapter.admit(capacity.checked_mul(size_of::<T>())?).ok()?;
            self.values
                .try_reserve_exact(capacity - self.values.len())
                .ok()?;
            if self.values.capacity() > capacity {
                return None;
            }
            self.admission = Some(admission);
        }
        Some(())
    }
}

fn frame(
    output: &mut AdmittedVec<u8>,
    bytes: &[u8],
    adapter: &dyn MySqlSourceAdapter,
) -> Option<()> {
    let len = u32::try_from(bytes.len()).ok()?;
    output.reserve(4 + bytes.len(), MAX_TOKENS_BYTES, adapter)?;
    output.values.extend_from_slice(&len.to_le_bytes());
    output.values.extend_from_slice(bytes);
    Some(())
}

#[derive(Default)]
pub(super) struct Collector {
    ranges: AdmittedVec<Range<usize>>,
    spans: AdmittedVec<Span>,
    source: Weak<SqlSourceOwner>,
    types: AdmittedVec<MySqlPlanLiteralType>,
    shape: AdmittedVec<u8>,
    fixed: AdmittedVec<u8>,
    started: bool,
    finished: bool,
    delimiter: Option<usize>,
    ddl: bool,
    fixed_clause: bool,
    null_test: bool,
    after_text: bool,
    after_text_slot: bool,
    expression_start: bool,
    call_word: bool,
    depth: usize,
    fixed_call_depth: Option<usize>,
    explicit_collation: bool,
    temporal: Option<MySqlPlanTemporal>,
    introducer: Option<&'static str>,
    after_period: bool,
}

impl Collector {
    /// None declines the whole key. Some(true) identifies a lexical NULL
    /// expression for the standalone scanner's native NULL reduction.
    pub(super) fn observe(
        &mut self,
        token: &Token,
        source: &SqlSourceOccurrence,
        span: Span,
        adapter: &dyn MySqlSourceAdapter,
        standalone: bool,
    ) -> Option<bool> {
        if self.finished {
            return Some(false);
        }
        let bytes = source.bytes().ok()?;
        if let Token::Whitespace(_) = token {
            // An optimizer comment has plan semantics. Its parser-owned
            // typed hints are outside the lexical key's supported domain.
            return (!bytes.starts_with(b"/*+")).then_some(false);
        }
        let word = match token {
            Token::Word(word) if word.quote_style.is_none() => Some(word.keyword),
            _ => None,
        };
        if !self.started {
            self.source = Arc::downgrade(source.owner()?);
            self.ddl = matches!(
                word,
                Some(
                    Keyword::CREATE
                        | Keyword::ALTER
                        | Keyword::DROP
                        | Keyword::TRUNCATE
                        | Keyword::RENAME
                )
            );
            if !self.ddl
                && !matches!(
                    word,
                    Some(
                        Keyword::SELECT
                            | Keyword::INSERT
                            | Keyword::UPDATE
                            | Keyword::DELETE
                            | Keyword::REPLACE
                            | Keyword::WITH
                    )
                )
            {
                return None;
            }
            self.started = true;
        }
        if matches!(token, Token::SemiColon | Token::EOF) {
            self.finished = true;
            if matches!(token, Token::SemiColon) {
                self.delimiter = Some(source.range().start);
            }
            return Some(false);
        }
        if self.explicit_collation {
            let Token::Word(name) = token else {
                return None;
            };
            let collation = adapter.plan_key_named_collation(&name.value)?;
            if let Some(MySqlPlanLiteralType::Text { domain, .. }) = self.types.values.last_mut() {
                domain.collation = collation;
                domain.explicit_collation = true;
            }
        }
        self.explicit_collation = self.after_text_slot && word == Some(Keyword::COLLATE);
        let text = matches!(token, Token::MySqlText(_));
        if self.after_text && text {
            // The grammar combines adjacent string tokens into one Item.
            return None;
        }
        self.after_text = text;
        if matches!(
            word,
            Some(
                Keyword::LIMIT
                    | Keyword::OFFSET
                    | Keyword::ORDER
                    | Keyword::GROUP
                    | Keyword::INTERVAL
                    | Keyword::LIKE
                    | Keyword::ESCAPE
                    | Keyword::REGEXP
                    | Keyword::RLIKE
            )
        ) {
            self.fixed_clause = true;
        }
        let introducer = self.introducer;
        self.introducer = match token {
            Token::Word(word) if !self.after_period && word.quote_style.is_none() => word
                .value
                .strip_prefix('_')
                .and_then(|name| adapter.plan_key_named_charset(name)),
            _ => None,
        };
        self.after_period = matches!(token, Token::Period);
        let temporal = self.temporal.take();
        self.temporal = match word {
            Some(Keyword::DATE) => Some(MySqlPlanTemporal::Date),
            Some(Keyword::TIME) => Some(MySqlPlanTemporal::Time),
            Some(Keyword::TIMESTAMP) => Some(MySqlPlanTemporal::Timestamp),
            _ => None,
        };
        let is_null = word == Some(Keyword::NULL);
        if standalone && is_null && self.ddl {
            // DDL has grammar-specific NULL productions. The command parser
            // supplies authoritative reductions when scanning those commands.
            return None;
        }
        let null_expression = is_null && !self.ddl && !self.null_test;
        self.null_test =
            word == Some(Keyword::IS) || (self.null_test && word == Some(Keyword::NOT));
        let boolean = matches!(word, Some(Keyword::TRUE | Keyword::FALSE));
        let expression_start = self.expression_start;
        self.advance_expression_context(token, word);
        let fixed = self.ddl
            || self.fixed_clause
            || self.fixed_call_depth.is_some()
            || (text && !expression_start)
            || boolean
            || (is_null && !null_expression)
            || (introducer.is_some() && matches!(token, Token::MySqlHexStringLiteral(..)));
        let literal = match token {
            Token::Number(number, false) => Some(number_type(number)?),
            Token::MySqlHexStringLiteral(digits, kind) => Some(MySqlPlanLiteralType::Binary {
                kind: *kind,
                digits: digits.len(),
            }),
            Token::MySqlText(_) if fixed => None,
            Token::MySqlText(value) => Some(match temporal {
                Some(kind) => MySqlPlanLiteralType::Temporal(kind),
                None => MySqlPlanLiteralType::Text {
                    domain: adapter.plan_key_text_type(value, introducer)?,
                    bytes: value.bytes().ok()?.len(),
                },
            }),
            _ if is_null => Some(MySqlPlanLiteralType::Null),
            _ => None,
        };
        self.after_text_slot = !fixed && matches!(literal, Some(MySqlPlanLiteralType::Text { .. }));
        self.shape.reserve(1, MAX_TOKENS_BYTES, adapter)?;
        match literal {
            Some(_) if fixed => {
                self.shape.values.push(2);
                frame(&mut self.fixed, bytes, adapter)?;
            }
            Some(kind) => {
                self.shape.values.push(1);
                self.ranges.reserve(1, MAX_LITERALS, adapter)?;
                self.spans.reserve(1, MAX_LITERALS, adapter)?;
                self.types.reserve(1, MAX_LITERALS, adapter)?;
                self.ranges.values.push(source.range());
                self.spans.values.push(span);
                self.types.values.push(kind);
            }
            None if (fixed && text) || boolean => {
                self.shape.values.push(2);
                frame(&mut self.fixed, bytes, adapter)?;
            }
            None => {
                self.shape.values.push(0);
                frame(&mut self.shape, bytes, adapter)?;
            }
        }
        Some(null_expression)
    }

    // A quoted alias is an identifier consumer even though the byte lexer
    // returns a text token. Likewise, literals inside call arguments can be
    // consumed while the function is fixed. Keep those operands in the key.
    fn advance_expression_context(&mut self, token: &Token, word: Option<Keyword>) {
        if matches!(token, Token::LParen) {
            self.depth += 1;
            if self.call_word && self.fixed_call_depth.is_none() {
                self.fixed_call_depth = Some(self.depth);
            }
        } else if matches!(token, Token::RParen) {
            if self.fixed_call_depth == Some(self.depth) {
                self.fixed_call_depth = None;
            }
            self.depth = self.depth.saturating_sub(1);
        }
        let value_word = matches!(
            word,
            Some(
                Keyword::SELECT
                    | Keyword::DISTINCT
                    | Keyword::DISTINCTROW
                    | Keyword::ALL
                    | Keyword::VALUES
                    | Keyword::VALUE
                    | Keyword::AND
                    | Keyword::OR
                    | Keyword::XOR
                    | Keyword::NOT
                    | Keyword::BETWEEN
                    | Keyword::WHEN
                    | Keyword::THEN
                    | Keyword::ELSE
                    | Keyword::WHERE
                    | Keyword::HAVING
                    | Keyword::ON
            )
        );
        self.expression_start = value_word
            || matches!(
                token,
                Token::Comma
                    | Token::LParen
                    | Token::Eq
                    | Token::Neq
                    | Token::Lt
                    | Token::Gt
                    | Token::LtEq
                    | Token::GtEq
                    | Token::Spaceship
                    | Token::Plus
                    | Token::Minus
                    | Token::Mul
                    | Token::Div
                    | Token::Mod
                    | Token::Tilde
                    | Token::Ampersand
                    | Token::Pipe
                    | Token::Caret
                    | Token::StringConcat
            )
            || (self.expression_start && (self.introducer.is_some() || self.temporal.is_some()));
        self.call_word = matches!(token, Token::Word(_))
            && !value_word
            && !matches!(
                word,
                Some(Keyword::IN | Keyword::EXISTS | Keyword::AS | Keyword::FROM | Keyword::JOIN)
            );
    }

    pub(super) fn finish(
        self,
        digest: [u8; 32],
        adapter: &dyn MySqlSourceAdapter,
    ) -> Option<Arc<MySqlPlanKeyScan>> {
        if !self.started || self.explicit_collation {
            return None;
        }
        let admission = adapter
            .admit(size_of::<MySqlPlanKeyScan>() + 2 * size_of::<usize>())
            .ok()?;
        Some(Arc::new(MySqlPlanKeyScan {
            key: MySqlPlanKey {
                digest,
                literal_types: self.types.values,
                fixed_literals: self.fixed.values,
                shape: self.shape.values,
            },
            literal_ranges: self.ranges.values,
            literal_spans: self.spans.values,
            source: self.source,
            delimiter: self.delimiter,
            _admission: [
                self.ranges.admission,
                self.spans.admission,
                self.types.admission,
                self.fixed.admission,
                self.shape.admission,
                Some(admission),
            ],
        }))
    }
}

fn number_type(number: &str) -> Option<MySqlPlanLiteralType> {
    if number.contains(['e', 'E']) {
        return Some(MySqlPlanLiteralType::Approximate);
    }
    if let Some((whole, fractional)) = number.split_once('.') {
        return Some(MySqlPlanLiteralType::Decimal {
            precision: whole.len() + fractional.len(),
            scale: fractional.len(),
        });
    }
    let kind = match number.parse::<u64>() {
        Ok(number) if number <= i32::MAX as u64 => MySqlPlanInteger::Int,
        Ok(number) if number <= i64::MAX as u64 => MySqlPlanInteger::Long,
        Ok(_) => MySqlPlanInteger::UnsignedLong,
        Err(_) if number.bytes().all(|byte| byte.is_ascii_digit()) => {
            return Some(MySqlPlanLiteralType::Decimal {
                precision: number.len(),
                scale: 0,
            });
        }
        Err(_) => return None,
    };
    Some(MySqlPlanLiteralType::Integer(kind))
}
