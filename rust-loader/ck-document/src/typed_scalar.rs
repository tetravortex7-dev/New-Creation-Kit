use crate::{
    CommandOutput, Document, DocumentRevision, Error, FormHandle, GmstNumericKind, KywdField,
    ScalarEdit, ScalarField, ScalarTarget,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedScalarField {
    GlobFltv,
    GmstData,
    KywdCnam,
    KywdTnam,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScalarValue {
    Float(f32),
    Signed(i32),
    Unsigned(u32),
    Rgb([u8; 3]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypedScalar {
    pub bits: u32,
    pub value: Option<ScalarValue>,
}

impl TypedScalar {
    fn float(bits: u32) -> Self {
        let number = f32::from_bits(bits);
        Self {
            bits,
            value: number.is_finite().then_some(ScalarValue::Float(number)),
        }
    }
}

impl Document {
    pub fn projected_typed_scalar(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: TypedScalarField,
    ) -> Result<TypedScalar, Error> {
        use TypedScalarField::*;
        self.check_overlay_revision(revision)?;
        let (bits, value) = match field {
            GlobFltv => {
                return Ok(TypedScalar::float(
                    self.projected_glob_fltv(revision, form)?,
                ))
            }
            GmstData => {
                let (kind, bits) = self.projected_gmst_numeric(revision, form)?;
                match kind {
                    GmstNumericKind::Float => return Ok(TypedScalar::float(bits)),
                    GmstNumericKind::IntegerI => (
                        bits,
                        ScalarValue::Signed(i32::from_le_bytes(bits.to_le_bytes())),
                    ),
                    GmstNumericKind::IntegerU => (bits, ScalarValue::Unsigned(bits)),
                }
            }
            KywdCnam => {
                let bits = self.projected_kywd_scalar(revision, form, KywdField::Cnam)?;
                let [r, g, b, _] = bits.to_le_bytes();
                (bits, ScalarValue::Rgb([r, g, b]))
            }
            KywdTnam => {
                let bits = self.projected_kywd_scalar(revision, form, KywdField::Tnam)?;
                (bits, ScalarValue::Unsigned(bits))
            }
        };
        Ok(TypedScalar {
            bits,
            value: Some(value),
        })
    }

    pub fn set_typed_scalar(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: TypedScalarField,
        value: ScalarValue,
    ) -> Result<CommandOutput, Error> {
        use ScalarValue::*;
        let current = self.projected_typed_scalar(revision, form, field)?;
        let bits = match (current.value, value) {
            (Some(Float(_)), Float(n)) if n.is_finite() => n.to_bits(),
            (Some(Float(_)), Float(_)) | (None, _) => {
                return Err(Error::InvalidSelection(
                    "typed scalar requires finite current and replacement values".into(),
                ))
            }
            (Some(Signed(_)), Signed(n)) => u32::from_le_bytes(n.to_le_bytes()),
            (Some(Unsigned(_)), Unsigned(n)) => n,
            (Some(Rgb(_)), Rgb([r, g, b])) => {
                u32::from_le_bytes([r, g, b, current.bits.to_le_bytes()[3]])
            }
            _ => return Err(Error::InvalidSelection("scalar kind mismatch".into())),
        };
        let field = match field {
            TypedScalarField::GlobFltv => ScalarField::GlobFltv,
            TypedScalarField::GmstData => ScalarField::GmstData,
            TypedScalarField::KywdCnam => ScalarField::Kywd(KywdField::Cnam),
            TypedScalarField::KywdTnam => ScalarField::Kywd(KywdField::Tnam),
        };
        self.apply_scalar_edits(
            revision,
            &[ScalarEdit {
                target: ScalarTarget::Handle(form),
                field,
                bits,
            }],
        )
    }
}
