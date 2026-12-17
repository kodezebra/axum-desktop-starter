use super::SeedRow;

#[rustfmt::skip]
pub const ROWS: &[SeedRow] = &[
    ("E43", "Unspecified severe protein energy malnutrition", "Paediatric & nutrition", "Nutrition & growth", "severe malnutrition wasted thin child protein energy", "SPECIFIC"),
    ("E42", "Kwashiorkor", "Paediatric & nutrition", "Nutrition & growth", "kwashiorkor oedema swollen belly severe malnutrition", "SPECIFIC"),
    ("E41", "Nutritional marasmus", "Paediatric & nutrition", "Nutrition & growth", "marasmus wasting severe thin skinny child", "SPECIFIC"),
    ("E44.0", "Moderate protein energy malnutrition", "Paediatric & nutrition", "Nutrition & growth", "moderate malnutrition underweight child poor growth", "SPECIFIC"),
    ("R62.8", "Failure to thrive and stunting", "Paediatric & nutrition", "Nutrition & growth", "failure to thrive stunting poor growth short child not gaining", "SPECIFIC"),
    ("E46", "Unspecified protein energy malnutrition", "Paediatric & nutrition", "Nutrition & growth", "undernutrition malnutrition thin child underweight", "SPECIFIC"),
    ("E50.9", "Vitamin A deficiency unspecified", "Paediatric & nutrition", "Nutrition & growth", "vitamin a deficiency night blindness eyes child", "SPECIFIC"),
    ("E55.0", "Rickets active", "Paediatric & nutrition", "Nutrition & growth", "rickets bow legs bowed legs vitamin d child bones", "SPECIFIC"),
    ("R56.0", "Febrile convulsions", "Paediatric & nutrition", "Common paediatric presentations", "febrile convulsion fit seizure fever child shaking", "SPECIFIC"),
    ("R62.0", "Delayed milestone attainment", "Paediatric & nutrition", "Common paediatric presentations", "developmental delay delayed milestones walking talking child", "SPECIFIC"),
    ("E86.0", "Dehydration", "Paediatric & nutrition", "Common paediatric presentations", "dehydration dry mouth diarrhoea child fluid loss", "SPECIFIC"),
    ("P36.9", "Bacterial sepsis of newborn unspecified", "Paediatric & nutrition", "Congenital & developmental", "newborn sepsis baby infection fever neonatal sepsis", "FALLBACK"),
    ("E03.1", "Congenital hypothyroidism without goitre", "Paediatric & nutrition", "Congenital & developmental", "congenital hypothyroidism newborn screening thyroid baby", "SPECIFIC"),
    ("Q90.9", "Down syndrome unspecified", "Paediatric & nutrition", "Congenital & developmental", "down syndrome trisomy 21 chromosomal baby learning", "RARE"),
    ("P59.9", "Neonatal jaundice unspecified", "Paediatric & nutrition", "Congenital & developmental", "newborn jaundice yellow baby neonatal jaundice", "SPECIFIC"),
];
