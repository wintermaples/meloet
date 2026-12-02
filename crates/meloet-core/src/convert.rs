//! The model's kinds as the protocol names them, and back.

use meloet_model::effects::EffectKind as ModelEffect;
use meloet_protocol::EffectKind;

pub(crate) fn model_effect(kind: EffectKind) -> ModelEffect {
    match kind {
        EffectKind::Eq4 => ModelEffect::Eq4,
        EffectKind::Compressor => ModelEffect::Compressor,
        EffectKind::Reverb => ModelEffect::Reverb,
        EffectKind::Delay => ModelEffect::Delay,
        EffectKind::Chorus => ModelEffect::Chorus,
        EffectKind::Limiter => ModelEffect::Limiter,
        EffectKind::Gate => ModelEffect::Gate,
        EffectKind::DeEsser => ModelEffect::DeEsser,
        EffectKind::Saturation => ModelEffect::Saturation,
        EffectKind::Multiband => ModelEffect::Multiband,
        EffectKind::DynamicEq => ModelEffect::DynamicEq,
    }
}

pub(crate) fn effect_kind(kind: ModelEffect) -> EffectKind {
    match kind {
        ModelEffect::Eq4 => EffectKind::Eq4,
        ModelEffect::Compressor => EffectKind::Compressor,
        ModelEffect::Reverb => EffectKind::Reverb,
        ModelEffect::Delay => EffectKind::Delay,
        ModelEffect::Chorus => EffectKind::Chorus,
        ModelEffect::Limiter => EffectKind::Limiter,
        ModelEffect::Gate => EffectKind::Gate,
        ModelEffect::DeEsser => EffectKind::DeEsser,
        ModelEffect::Saturation => EffectKind::Saturation,
        ModelEffect::Multiband => EffectKind::Multiband,
        ModelEffect::DynamicEq => EffectKind::DynamicEq,
    }
}
