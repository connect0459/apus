use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn for_elements(
        &mut self,
        line: u32,
        var: &str,
        array: TExpr,
        elem: Ty,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let array_ty = array.ty();
        let held = self.temp(array_ty);
        let position = self.temp(Ty::Int);
        let count = |held: LocalId| TExpr::Field {
            base: Box::new(TExpr::Local(held, array_ty)),
            index: ARRAY_COUNT,
            ty: Ty::Int,
        };
        self.scopes.push(HashMap::new());
        let result = self.declare(line, var, elem, false).and_then(|local| {
            let mut stmts = vec![
                TStmt::Let {
                    local,
                    init: TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![
                            TExpr::Local(held, array_ty),
                            TExpr::Local(position, Ty::Int),
                        ],
                        ty: elem,
                    },
                },
                TStmt::Assign {
                    local: position,
                    value: TExpr::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(TExpr::Local(position, Ty::Int)),
                        rhs: Box::new(TExpr::Int(1)),
                    },
                },
            ];
            stmts.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
            Ok(TStmt::While {
                cond: TExpr::Binary {
                    op: BinOp::Lt,
                    lhs: Box::new(TExpr::Local(position, Ty::Int)),
                    rhs: Box::new(count(held)),
                },
                body: stmts,
            })
        });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: array,
                },
                TStmt::Let {
                    local: position,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    pub(super) fn for_characters(
        &mut self,
        line: u32,
        var: &str,
        text: TExpr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let held = self.temp(Ty::Str);
        let offset = self.temp(Ty::Int);
        self.scopes.push(HashMap::new());
        let result = self.declare(line, var, Ty::Char, false).and_then(|local| {
            let mut stmts = vec![
                TStmt::Let {
                    local,
                    init: TExpr::StrOp {
                        op: StrOp::CharAt,
                        args: vec![TExpr::Local(held, Ty::Str), TExpr::Local(offset, Ty::Int)],
                    },
                },
                TStmt::Assign {
                    local: offset,
                    value: TExpr::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(TExpr::Local(offset, Ty::Int)),
                        rhs: Box::new(TExpr::StrOp {
                            op: StrOp::CharWidth,
                            args: vec![TExpr::Local(local, Ty::Char)],
                        }),
                    },
                },
            ];
            stmts.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
            Ok(TStmt::While {
                cond: TExpr::Binary {
                    op: BinOp::Lt,
                    lhs: Box::new(TExpr::Local(offset, Ty::Int)),
                    rhs: Box::new(TExpr::StrOp {
                        op: StrOp::Count,
                        args: vec![TExpr::Local(held, Ty::Str)],
                    }),
                },
                body: stmts,
            })
        });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: text,
                },
                TStmt::Let {
                    local: offset,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    pub(super) fn character_literal(line: u32, text: &str) -> CResult<TExpr> {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(TExpr::Char(u32::from(c))),
            _ => Err(CheckError::at(
                line,
                "a Character literal must hold exactly one character",
            )),
        }
    }

    pub(super) fn character_conversion(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "Character takes exactly one unlabeled argument";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Char);
        let value = self.value(arg.value())?;
        match value.ty() {
            Ty::Char => Ok(value),
            Ty::Int => Ok(TExpr::StrOp {
                op: StrOp::CharFromInt,
                args: vec![value],
            }),
            Ty::Str => Ok(TExpr::StrOp {
                op: StrOp::CharFromString,
                args: vec![value],
            }),
            other => Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to Character",
                    self.name_of(other)
                ),
            )),
        }
    }

    pub(super) fn unicode_scalar_conversion(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "UnicodeScalar takes exactly one unlabeled argument";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Int);
        let value = self.value(arg.value())?;
        if value.ty() != Ty::Int {
            return self.character_conversion(line, args);
        }
        let optional = self.sigs.optional_of(Ty::Char)?;
        let held = self.temp(Ty::Int);
        let local = || Box::new(TExpr::Local(held, Ty::Int));
        let compare = |op: BinOp, bound: i64| TExpr::Binary {
            op,
            lhs: local(),
            rhs: Box::new(TExpr::Int(bound)),
        };
        let and = |lhs: TExpr, rhs: TExpr| TExpr::Binary {
            op: BinOp::And,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        };
        let first = TExpr::Binary {
            op: BinOp::Ge,
            lhs: Box::new(TExpr::Bind {
                local: held,
                init: Box::new(value),
            }),
            rhs: Box::new(TExpr::Int(0)),
        };
        let surrogate = and(compare(BinOp::Ge, 0xD800), compare(BinOp::Le, 0xDFFF));
        let valid = and(
            and(first, compare(BinOp::Le, 0x10FFFF)),
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(surrogate),
            },
        );
        Ok(TExpr::Select {
            cond: Box::new(valid),
            then: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![
                    TExpr::Int(SOME_CASE as i64),
                    TExpr::StrOp {
                        op: StrOp::CharFromInt,
                        args: vec![TExpr::Local(held, Ty::Int)],
                    },
                ],
            }),
            otherwise: Box::new(self.none_of(optional)),
            ty: optional,
        })
    }

    pub(super) fn character_property(
        &mut self,
        line: u32,
        base: TExpr,
        name: &str,
    ) -> CResult<TExpr> {
        let value = TExpr::StrOp {
            op: StrOp::CharValue,
            args: vec![base],
        };
        let ranges: &[(i64, i64)] = match name {
            "unicodeValue" => return Ok(value),
            "isLetter" => &[(65, 90), (97, 122)],
            "isNumber" => &[(48, 57)],
            "isUppercase" => &[(65, 90)],
            "isLowercase" => &[(97, 122)],
            "isWhitespace" => &[(9, 13), (32, 32)],
            "isPunctuation" => &[(33, 47), (58, 64), (91, 96), (123, 126)],
            "isASCII" => &[(0, 127)],
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("Character has no member '{name}'"),
                ));
            }
        };
        let held = self.temp(Ty::Int);
        let mut source = Some(value);
        let mut any: Option<TExpr> = None;
        for (low, high) in ranges {
            let operand = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, Ty::Int),
            };
            let inside = TExpr::Binary {
                op: BinOp::And,
                lhs: Box::new(TExpr::Binary {
                    op: BinOp::Ge,
                    lhs: Box::new(operand),
                    rhs: Box::new(TExpr::Int(*low)),
                }),
                rhs: Box::new(TExpr::Binary {
                    op: BinOp::Le,
                    lhs: Box::new(TExpr::Local(held, Ty::Int)),
                    rhs: Box::new(TExpr::Int(*high)),
                }),
            };
            any = Some(match any {
                None => inside,
                Some(before) => TExpr::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(before),
                    rhs: Box::new(inside),
                },
            });
        }
        Ok(any.unwrap_or(TExpr::Bool(false)))
    }

    pub(super) fn number_conversion(
        &mut self,
        line: u32,
        target: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let [arg] = args else {
            return Err(CheckError::at(
                line,
                format!("{target} takes exactly one unlabeled argument"),
            ));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(
                line,
                format!("{target} takes exactly one unlabeled argument"),
            ));
        }
        let value = self.value(arg.value())?;
        let (want, op) = if target == "Double" {
            (Ty::Double, UnaryOp::ToDouble)
        } else {
            (Ty::Int, UnaryOp::ToInt)
        };
        match (value.ty(), want) {
            (found, wanted) if found == wanted => Ok(value),
            (Ty::Int, Ty::Double) | (Ty::Double, Ty::Int) => Ok(TExpr::Unary {
                op,
                expr: Box::new(value),
            }),
            (found, _) => Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to {target}",
                    self.name_of(found)
                ),
            )),
        }
    }

    pub(super) fn string_conversion(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "String takes exactly one unlabeled argument";
        if let [value, radix, rest @ ..] = args
            && value.label().is_none()
            && radix.label() == Some("radix")
        {
            let uppercase = match rest {
                [] => Arg::new(
                    Some("uppercase".to_string()),
                    Expr::new(line, ExprKind::Bool(false)),
                ),
                [one] if one.label() == Some("uppercase") => one.clone(),
                _ => return Err(CheckError::at(line, usage)),
            };
            self.expected = Some(Ty::Int);
            let number = self.value(value.value())?;
            let given = [radix.clone(), uppercase];
            return self.library_call(line, "_intText", "String", vec![number], &given);
        }
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        let describing = arg.label() == Some("describing");
        if arg.label().is_some() && !describing {
            return Err(CheckError::at(line, usage));
        }
        let value = self.value(arg.value())?;
        if !describing && self.shows_by_default(value.ty()) && !self.is_describable(value.ty()) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to String",
                    self.name_of(value.ty())
                ),
            ));
        }
        self.text_of(line, value)
    }

    pub(super) fn text_of(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        match value.ty() {
            Ty::Str => Ok(value),
            Ty::Char => Ok(TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![value],
            }),
            Ty::Int => Ok(TExpr::StrOp {
                op: StrOp::FromInt,
                args: vec![value],
            }),
            Ty::Double if self.lenient_text && self.sigs.func("_doubleText").is_none() => {
                Ok(self.type_name_text(value))
            }
            Ty::Double => self.library_call(line, "_doubleText", "String", vec![value], &[]),
            Ty::Bool => Ok(TExpr::Select {
                cond: Box::new(value),
                then: Box::new(TExpr::Str("true".to_string())),
                otherwise: Box::new(TExpr::Str("false".to_string())),
                ty: Ty::Str,
            }),
            Ty::Void => Ok(TExpr::Then {
                value: Box::new(TExpr::Str("()".to_string())),
                after: vec![TStmt::Eval(value)],
            }),
            other if self.sigs.func_parts(other).is_some() => Ok(TExpr::Then {
                value: Box::new(TExpr::Str("(Function)".to_string())),
                after: vec![TStmt::Eval(value)],
            }),
            Ty::Enum(_) if !self.is_describable(value.ty()) => Ok(self.enum_name(value)),
            other if other.is_param_like() => Ok(generic_text(GENERIC_TEXT, value)),
            other if self.sigs.meta_target(other).is_some() => Ok(self.meta_text(value)),
            other if self.sigs.tuple_elements(other).is_some() => self.tuple_text(line, value),
            other if self.sigs.array_element(other).is_some() => Ok(self.array_text(value)),
            other if self.sigs.table_parts(other).is_some() => Ok(self.table_text(value)),
            other if self.is_describable(other) => self.description_of(line, value),
            other if self.shows_dynamically(other) => Ok(self.dynamic_text(value, SHOW)),
            other if self.sigs.unwrapped(other).is_some() => self.optional_text(line, value),
            other if self.is_payload_enum(other) => self.payload_enum_text(line, value),
            other if other.is_class() && self.sigs.is_declared_struct(other) => {
                Ok(self.class_text(value))
            }
            other if self.sigs.is_declared_struct(other) => self.struct_text(line, value),
            _ if self.lenient_text => Ok(self.type_name_text(value)),
            other => Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to String",
                    self.name_of(other)
                ),
            )),
        }
    }

    /// What a value of a type without a text of its own is shown as, where no
    /// error can be reported to the user.
    fn type_name_text(&self, value: TExpr) -> TExpr {
        TExpr::Then {
            value: Box::new(TExpr::Str(self.sigs.runtime_name(value.ty()))),
            after: vec![TStmt::Eval(value)],
        }
    }

    pub(super) fn shows_dynamically(&self, ty: Ty) -> bool {
        self.sigs.existential_protocol(ty).is_some()
    }

    pub(super) fn dynamic_text(&self, value: TExpr, method: &str) -> TExpr {
        let protocol = self
            .sigs
            .existential_protocol(value.ty())
            .unwrap_or_default();
        TExpr::Dispatch {
            protocol,
            method: method.to_string(),
            args: vec![value],
            ret: Ty::Str,
        }
    }

    pub(super) fn shows_by_default(&self, ty: Ty) -> bool {
        self.shows_dynamically(ty)
            || self.sigs.unwrapped(ty).is_some()
            || self.sigs.table_parts(ty).is_some()
            || self.sigs.is_declared_struct(ty)
            || self.is_payload_enum(ty)
    }

    pub(super) fn is_payload_enum(&self, ty: Ty) -> bool {
        self.sigs.unwrapped(ty).is_none()
            && self.sigs.enum_of(ty).is_some_and(|sig| sig.has_payload())
    }

    #[inline(never)]
    fn payload_enum_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let ty = value.ty();
        let Some(sig) = self.sigs.enum_of(ty) else {
            return Err(CheckError::at(line, "internal error: not an enum"));
        };
        let held = self.temp(ty);
        let concat = |left: TExpr, right: TExpr| text_op(StrOp::Concat, vec![left, right]);
        let mut texts = Vec::with_capacity(sig.cases().len());
        for case in sig.cases() {
            let mut text = TExpr::Str(case.name().to_string());
            if !case.payload().is_empty() {
                text = concat(text, TExpr::Str("(".to_string()));
                for (position, element) in case.payload().iter().enumerate() {
                    let label = match case.labels().get(position) {
                        Some(Some(label)) => format!("{label}: "),
                        _ => String::new(),
                    };
                    let separator = if position == 0 { "" } else { ", " };
                    text = concat(text, TExpr::Str(format!("{separator}{label}")));
                    let member = TExpr::Field {
                        base: Box::new(TExpr::Local(held, ty)),
                        index: case.slots()[position],
                        ty: *element,
                    };
                    text = concat(text, self.element_text(line, member)?);
                }
                text = concat(text, TExpr::Str(")".to_string()));
            }
            texts.push(text);
        }
        let tag = |source: TExpr| TExpr::Field {
            base: Box::new(source),
            index: 0,
            ty: Ty::Int,
        };
        let mut source = Some(value);
        let mut conditions = Vec::with_capacity(texts.len());
        for index in 0..texts.len() {
            let base = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            conditions.push(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(tag(base)),
                rhs: Box::new(TExpr::Int(i64::try_from(index).unwrap_or(i64::MAX))),
            });
        }
        let mut result = TExpr::Str(String::new());
        for (cond, text) in conditions.into_iter().zip(texts).rev() {
            result = TExpr::Select {
                cond: Box::new(cond),
                then: Box::new(text),
                otherwise: Box::new(result),
                ty: Ty::Str,
            };
        }
        Ok(result)
    }

    #[inline(never)]
    fn optional_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let ty = value.ty();
        let Some(inner) = self.sigs.unwrapped(ty) else {
            return Err(CheckError::at(line, "internal error: not an optional"));
        };
        let held = self.temp(ty);
        let present = Self::is_some(held, value);
        let payload = TExpr::Field {
            base: Box::new(TExpr::Local(held, ty)),
            index: 1,
            ty: inner,
        };
        let shown = self.element_text(line, payload)?;
        let wrapped = text_op(
            StrOp::Concat,
            vec![
                text_op(
                    StrOp::Concat,
                    vec![TExpr::Str("Optional(".to_string()), shown],
                ),
                TExpr::Str(")".to_string()),
            ],
        );
        Ok(TExpr::Select {
            cond: Box::new(present),
            then: Box::new(wrapped),
            otherwise: Box::new(TExpr::Str("nil".to_string())),
            ty: Ty::Str,
        })
    }

    fn class_text(&mut self, value: TExpr) -> TExpr {
        let name = TExpr::DescName(Box::new(TExpr::Field {
            base: Box::new(value),
            index: DESC_SLOT,
            ty: Ty::Int,
        }));
        text_op(StrOp::Concat, vec![TExpr::Str("main.".to_string()), name])
    }

    #[inline(never)]
    fn struct_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let ty = value.ty();
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return Err(CheckError::at(line, "internal error: not a struct"));
        };
        let Some(sig) = self.sigs.struct_sig(id) else {
            return Err(CheckError::at(line, "internal error: unknown struct"));
        };
        let names: Vec<String> = sig
            .fields()
            .iter()
            .filter(|field| !field.is_hidden())
            .map(|field| field.name().to_string())
            .collect();
        let head = format!("{}(", short_name(&self.name_of(ty)));
        if names.is_empty() {
            return Ok(TExpr::Then {
                value: Box::new(TExpr::Str(format!("{head})"))),
                after: vec![TStmt::Eval(value)],
            });
        }
        let held = self.temp(ty);
        let mut source = Some(value);
        let concat = |left: TExpr, right: TExpr| text_op(StrOp::Concat, vec![left, right]);
        let mut text = TExpr::Str(head);
        for (position, name) in names.iter().enumerate() {
            let label = if position == 0 {
                format!("{name}: ")
            } else {
                format!(", {name}: ")
            };
            text = concat(text, TExpr::Str(label));
            let base = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            let member = self.field_of(line, base, name)?;
            let shown = self.element_text(line, member)?;
            text = concat(text, shown);
        }
        Ok(concat(text, TExpr::Str(")".to_string())))
    }

    pub(super) fn is_describable(&self, ty: Ty) -> bool {
        self.sigs.conforms(ty, CUSTOM_STRING_CONVERTIBLE)
    }

    pub(super) fn description_of(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let text = self.field_of(line, value, "description")?;
        self.expect(line, Ty::Str, text.ty())?;
        Ok(text)
    }

    pub(super) fn element_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let quote = |text: TExpr| {
            text_op(
                StrOp::Concat,
                vec![
                    text_op(StrOp::Concat, vec![TExpr::Str("\"".to_string()), text]),
                    TExpr::Str("\"".to_string()),
                ],
            )
        };
        match value.ty() {
            Ty::Str => Ok(quote(value)),
            Ty::Char => Ok(quote(text_op(StrOp::FromChar, vec![value]))),
            other if other.is_param_like() => Ok(generic_text(GENERIC_ELEMENT_TEXT, value)),
            other if self.shows_dynamically(other) && !self.is_describable(other) => {
                Ok(self.dynamic_text(value, SHOW_ELEMENT))
            }
            _ => self.text_of(line, value),
        }
    }

    pub(super) fn array_text(&self, value: TExpr) -> TExpr {
        TExpr::Call {
            callee: ARRAY_TEXT.to_string(),
            type_args: vec![value.ty()],
            args: vec![value],
            ret: Ty::Str,
        }
    }

    pub(super) fn table_text(&self, value: TExpr) -> TExpr {
        TExpr::Call {
            callee: TABLE_TEXT.to_string(),
            type_args: vec![value.ty()],
            args: vec![value],
            ret: Ty::Str,
        }
    }

    pub(super) fn tuple_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let ty = value.ty();
        let Some(elements) = self.sigs.tuple_elements(ty) else {
            return Err(CheckError::at(line, "internal error: not a tuple"));
        };
        let labels = self.sigs.tuple_labels(ty).unwrap_or_default();
        let held = self.temp(ty);
        let mut source = Some(value);
        let concat = |left: TExpr, right: TExpr| text_op(StrOp::Concat, vec![left, right]);
        let literal = |text: &str| TExpr::Str(text.to_string());
        let mut text = literal("(");
        for (index, element) in elements.iter().enumerate() {
            if index > 0 {
                text = concat(text, literal(", "));
            }
            if let Some(Some(label)) = labels.get(index) {
                text = concat(text, literal(&format!("{label}: ")));
            }
            let base = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            let field = TExpr::Field {
                base: Box::new(base),
                index,
                ty: *element,
            };
            let shown = match *element {
                Ty::Int => text_op(StrOp::FromInt, vec![field]),
                Ty::Double => self.text_of(line, field)?,
                Ty::Bool => TExpr::Select {
                    cond: Box::new(field),
                    then: Box::new(literal("true")),
                    otherwise: Box::new(literal("false")),
                    ty: Ty::Str,
                },
                Ty::Str => concat(concat(literal("\""), field), literal("\"")),
                Ty::Char => concat(
                    concat(literal("\""), text_op(StrOp::FromChar, vec![field])),
                    literal("\""),
                ),
                Ty::Enum(_) if !self.is_describable(*element) => self.enum_name(field),
                other if self.sigs.tuple_elements(other).is_some() => {
                    self.tuple_text(line, field)?
                }
                other if self.sigs.array_element(other).is_some() => self.array_text(field),
                other if self.is_describable(other) => self.description_of(line, field)?,
                other if self.shows_dynamically(other) => self.element_text(line, field)?,
                other if self.shows_by_default(other) || self.lenient_text => {
                    self.text_of(line, field)?
                }
                other => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "cannot print a tuple that holds a value of type {}",
                            self.name_of(other)
                        ),
                    ));
                }
            };
            text = concat(text, shown);
        }
        Ok(concat(text, literal(")")))
    }

    pub(super) fn enum_name(&mut self, value: TExpr) -> TExpr {
        let ty = value.ty();
        let names: Vec<String> = self
            .sigs
            .enum_of(ty)
            .map(|sig| sig.cases().iter().map(|c| c.name().to_string()).collect())
            .unwrap_or_default();
        let held = self.temp(ty);
        let mut subject = Some(value);
        let mut conditions: Vec<(TExpr, String)> = Vec::new();
        for (index, name) in names.iter().enumerate().take(names.len().saturating_sub(1)) {
            let lhs = match subject.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            conditions.push((
                TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(lhs),
                    rhs: Box::new(TExpr::EnumCase { ty, index }),
                },
                name.clone(),
            ));
        }
        let mut result = TExpr::Str(names.last().cloned().unwrap_or_default());
        for (condition, name) in conditions.into_iter().rev() {
            result = TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::Str(name)),
                otherwise: Box::new(result),
                ty: Ty::Str,
            };
        }
        result
    }

    pub(super) fn string_end(&mut self, text: TExpr, first: bool) -> TExpr {
        let optional = self.sigs.optional_of(Ty::Char).unwrap_or(Ty::Int);
        let held = self.temp(Ty::Str);
        let source = TExpr::Local(held, Ty::Str);
        let character = if first {
            TExpr::StrOp {
                op: StrOp::CharAt,
                args: vec![source, TExpr::Int(0)],
            }
        } else {
            TExpr::StrOp {
                op: StrOp::LastChar,
                args: vec![source],
            }
        };
        TExpr::Select {
            cond: Box::new(TExpr::StrOp {
                op: StrOp::IsEmpty,
                args: vec![TExpr::Bind {
                    local: held,
                    init: Box::new(text),
                }],
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![TExpr::Int(SOME_CASE as i64), character],
            }),
            ty: optional,
        }
    }

    pub(super) fn character_method(
        &mut self,
        line: u32,
        receiver: TExpr,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let op = match name {
            "uppercased" => StrOp::Uppercased,
            "lowercased" => StrOp::Lowercased,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("Character has no method '{name}'"),
                ));
            }
        };
        if !args.is_empty() {
            return Err(CheckError::at(line, format!("'{name}' takes no arguments")));
        }
        Ok(TExpr::StrOp {
            op,
            args: vec![TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![receiver],
            }],
        })
    }

    pub(super) fn string_method(
        &mut self,
        line: u32,
        receiver: TExpr,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let whole = match name {
            "reversed" => Some(StrOp::Reversed),
            "uppercased" => Some(StrOp::Uppercased),
            "lowercased" => Some(StrOp::Lowercased),
            "trimmed" => Some(StrOp::Trimmed),
            _ => None,
        };
        if let Some(op) = whole {
            if !args.is_empty() {
                return Err(CheckError::at(line, format!("'{name}' takes no arguments")));
            }
            return Ok(TExpr::StrOp {
                op,
                args: vec![receiver],
            });
        }
        if args.first().and_then(Arg::label) == Some("while") {
            let callee = match name {
                "prefix" => Some("_stringPrefixWhile"),
                "drop" => Some("_stringDropWhile"),
                _ => None,
            };
            if let Some(callee) = callee {
                return self.library_call(line, callee, name, vec![receiver], args);
            }
        }
        if name == "replacingOccurrences" {
            return self.string_replacement(line, receiver, args);
        }
        if name == "firstIndex" {
            return self.string_first_index(line, receiver, args);
        }
        if matches!(name, "index" | "distance") {
            return self.string_index_method(line, name, args);
        }
        if name == "split" {
            return self.string_split(line, receiver, args);
        }
        let counted = match name {
            "prefix" => Some(StrOp::Prefix),
            "suffix" => Some(StrOp::Suffix),
            "dropFirst" => Some(StrOp::DropFirst),
            "dropLast" => Some(StrOp::DropLast),
            _ => None,
        };
        if let Some(op) = counted {
            let usage = format!("'{name}' takes exactly one unlabeled argument");
            let [arg] = args else {
                return Err(CheckError::at(line, usage));
            };
            if arg.label().is_some() {
                return Err(CheckError::at(line, usage));
            }
            self.expected = Some(Ty::Int);
            let value = self.value(arg.value())?;
            self.expect(line, Ty::Int, value.ty())?;
            return Ok(TExpr::StrOp {
                op,
                args: vec![receiver, value],
            });
        }
        let op = match name {
            "hasPrefix" => StrOp::HasPrefix,
            "hasSuffix" => StrOp::HasSuffix,
            "contains" => StrOp::Contains,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("String has no method '{name}'"),
                ));
            }
        };
        let usage = format!("'{name}' takes exactly one unlabeled argument");
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Str);
        let mut value = self.value(arg.value())?;
        if op == StrOp::Contains && value.ty() == Ty::Char {
            value = TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![value],
            };
        }
        self.expect(line, Ty::Str, value.ty())?;
        Ok(TExpr::StrOp {
            op,
            args: vec![receiver, value],
        })
    }

    pub(super) fn string_split(
        &mut self,
        line: u32,
        receiver: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = "'split' takes the label 'separator:'";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != Some("separator") {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Str);
        let mut separator = self.value(arg.value())?;
        if separator.ty() == Ty::Char {
            separator = text_op(StrOp::FromChar, vec![separator]);
        }
        self.expect(line, Ty::Str, separator.ty())?;
        let parts = self.sigs.array_of(Ty::Str, line)?;
        Ok(TExpr::Call {
            callee: SPLIT.to_string(),
            type_args: vec![Ty::Str],
            args: vec![receiver, separator],
            ret: parts,
        })
    }

    pub(super) fn array_joined(
        &mut self,
        line: u32,
        receiver: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let separator = match args {
            [] => TExpr::Str(String::new()),
            [arg] if arg.label() == Some("separator") => {
                self.expected = Some(Ty::Str);
                let value = self.value(arg.value())?;
                self.expect(line, Ty::Str, value.ty())?;
                value
            }
            _ => {
                return Err(CheckError::at(
                    line,
                    "'joined' takes no argument or the label 'separator:'",
                ));
            }
        };
        let strings = self.sigs.array_of(Ty::Str, line)?;
        if receiver.ty() != strings {
            return Err(CheckError::at(
                line,
                format!(
                    "'joined' needs an array of String, but found {}",
                    self.name_of(receiver.ty())
                ),
            ));
        }
        Ok(TExpr::Call {
            callee: JOINED.to_string(),
            type_args: vec![Ty::Str],
            args: vec![receiver, separator],
            ret: Ty::Str,
        })
    }

    pub(super) fn string_position(&self, offset: TExpr) -> CResult<TExpr> {
        let ty = self.sigs.string_index()?;
        Ok(self.sigs.construct(ty, vec![offset]))
    }

    pub(super) fn string_offset(&mut self, expr: &Expr) -> CResult<TExpr> {
        let value = self.value(expr)?;
        if value.ty() == self.sigs.string_index()? {
            return Ok(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            });
        }
        self.expect(expr.line(), Ty::Int, value.ty())?;
        Ok(value)
    }

    pub(super) fn string_index_method(
        &mut self,
        line: u32,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = "'index' takes 'after:', 'before:' or an index and 'offsetBy:'; 'distance' takes 'from:' and 'to:'";
        let labels: Vec<Option<&str>> = args.iter().map(Arg::label).collect();
        let index = self.sigs.string_index()?;
        let offset = |cx: &mut Self, arg: &Arg| -> CResult<TExpr> {
            cx.expected = Some(index);
            let value = cx.value(arg.value())?;
            cx.expect(line, index, value.ty())?;
            Ok(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            })
        };
        match (name, labels.as_slice()) {
            ("index", [Some("after")]) => {
                let at = offset(self, &args[0])?;
                self.string_position(compare(BinOp::Add, at, TExpr::Int(1)))
            }
            ("index", [Some("before")]) => {
                let at = offset(self, &args[0])?;
                self.string_position(compare(BinOp::Sub, at, TExpr::Int(1)))
            }
            ("index", [None, Some("offsetBy")]) => {
                let at = offset(self, &args[0])?;
                let by = self.int_value(args[1].value())?;
                self.string_position(compare(BinOp::Add, at, by))
            }
            ("distance", [Some("from"), Some("to")]) => {
                let from = offset(self, &args[0])?;
                let to = offset(self, &args[1])?;
                Ok(compare(BinOp::Sub, to, from))
            }
            _ => Err(CheckError::at(line, usage)),
        }
    }

    pub(super) fn string_subscript(&mut self, text: TExpr, index: &Expr) -> CResult<TExpr> {
        if let ExprKind::Range { lo, hi, inclusive } = index.kind() {
            let low = self.string_offset(lo)?;
            let mut high = self.string_offset(hi)?;
            if *inclusive {
                high = compare(BinOp::Add, high, TExpr::Int(1));
            }
            return Ok(text_op(StrOp::ScalarSlice, vec![text, low, high]));
        }
        let position = self.string_offset(index)?;
        Ok(text_op(StrOp::ScalarAt, vec![text, position]))
    }

    pub(super) fn string_replacement(
        &mut self,
        line: u32,
        receiver: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = "'replacingOccurrences' takes the labels 'of:' and 'with:'";
        let [target, replacement] = args else {
            return Err(CheckError::at(line, usage));
        };
        if target.label() != Some("of") || replacement.label() != Some("with") {
            return Err(CheckError::at(line, usage));
        }
        let mut values = vec![receiver];
        for arg in [target, replacement] {
            self.expected = Some(Ty::Str);
            let value = self.value(arg.value())?;
            self.expect(line, Ty::Str, value.ty())?;
            values.push(value);
        }
        Ok(TExpr::StrOp {
            op: StrOp::Replace,
            args: values,
        })
    }

    pub(super) fn string_first_index(
        &mut self,
        line: u32,
        receiver: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = "'firstIndex' takes the label 'of:'";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != Some("of") {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Char);
        let needle = self.value(arg.value())?;
        self.expect(line, Ty::Char, needle.ty())?;
        let optional = self.sigs.optional_of(self.sigs.string_index()?)?;
        let text = self.temp(Ty::Str);
        let at = self.temp(Ty::Int);
        let found = TExpr::Bind {
            local: at,
            init: Box::new(TExpr::StrOp {
                op: StrOp::ByteIndex,
                args: vec![
                    TExpr::Bind {
                        local: text,
                        init: Box::new(receiver),
                    },
                    TExpr::StrOp {
                        op: StrOp::FromChar,
                        args: vec![needle],
                    },
                ],
            }),
        };
        Ok(TExpr::Select {
            cond: Box::new(TExpr::Binary {
                op: BinOp::Lt,
                lhs: Box::new(found),
                rhs: Box::new(TExpr::Int(0)),
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![
                    TExpr::Int(SOME_CASE as i64),
                    self.string_position(TExpr::StrOp {
                        op: StrOp::ScalarCount,
                        args: vec![TExpr::Local(text, Ty::Str), TExpr::Local(at, Ty::Int)],
                    })?,
                ],
            }),
            ty: optional,
        })
    }
}

fn short_name(name: &str) -> String {
    let (base, rest) = name.split_once('<').map_or((name, ""), |(b, r)| (b, r));
    let base = base.rsplit('.').next().unwrap_or(base);
    if rest.is_empty() {
        base.to_string()
    } else {
        format!("{base}<{rest}")
    }
}

fn generic_text(callee: &str, value: TExpr) -> TExpr {
    TExpr::Call {
        callee: callee.to_string(),
        type_args: vec![value.ty()],
        args: vec![value],
        ret: Ty::Str,
    }
}
