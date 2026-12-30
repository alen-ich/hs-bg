pub(crate) const TRIBES: &[(&str, &str)] = &[
    ("BEAST", "Beasts"),
    ("DEMON", "Demons"),
    ("DRAGON", "Dragons"),
    ("ELEMENTAL", "Elementals"),
    ("MECHANICAL", "Mechs"),
    ("MURLOC", "Murlocs"),
    ("NAGA", "Naga"),
    ("PIRATE", "Pirates"),
    ("QUILBOAR", "Quilboar"),
    ("UNDEAD", "Undead"),
    ("ABERRATION", "Aberrations"),
];

pub(crate) fn name(race: &str) -> Option<&'static str> {
    TRIBES
        .iter()
        .find_map(|&(key, label)| (key == race).then_some(label))
}
