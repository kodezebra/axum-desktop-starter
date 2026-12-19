/**
 * SmartPhrase-lite: seeded system phrases available to every clinician.
 * Personal phrases live in the DB (note_phrases, per user) and override
 * system phrases with the same abbreviation. Expansions are generic
 * boilerplate only — no patient-specific assertions.
 */
export const SYSTEM_PHRASES: Record<string, string> = {
  // Aliases: several friendly keys may point at one expansion; the
  // short forms stay as shortcuts for fast typists.
  rosneg: 'Denies fever, cough, vomiting, diarrhoea, chest pain and dysuria.',
  'ros-neg': 'Denies fever, cough, vomiting, diarrhoea, chest pain and dysuria.',
  'neg-review': 'Denies fever, cough, vomiting, diarrhoea, chest pain and dysuria.',
  'no-symptoms': 'Denies fever, cough, vomiting, diarrhoea, chest pain and dysuria.',
  'review-negative': 'Denies fever, cough, vomiting, diarrhoea, chest pain and dysuria.',
  examnorm: 'Alert and comfortable. Chest clear, heart sounds normal, abdomen soft and non-tender.',
  'exam-normal': 'Alert and comfortable. Chest clear, heart sounds normal, abdomen soft and non-tender.',
  'normal-exam': 'Alert and comfortable. Chest clear, heart sounds normal, abdomen soft and non-tender.',
  planfu: 'Review in 3 days, sooner if worsening. Return if fever persists, vomiting, or signs of dehydration.',
  'follow-up': 'Review in 3 days, sooner if worsening. Return if fever persists, vomiting, or signs of dehydration.',
  'review-3days': 'Review in 3 days, sooner if worsening. Return if fever persists, vomiting, or signs of dehydration.',
  'return-if-worsening': 'Review in 3 days, sooner if worsening. Return if fever persists, vomiting, or signs of dehydration.',
  malaria: 'Fever pattern noted. Malaria parasite test sent; treatment per result and current guidelines.',
  'malaria-test': 'Fever pattern noted. Malaria parasite test sent; treatment per result and current guidelines.',
  'fever-plan': 'Fever pattern noted. Malaria parasite test sent; treatment per result and current guidelines.',
  uti: 'Dysuria and frequency noted. Urinalysis sent; antibiotics per result.',
  'uti-symptoms': 'Dysuria and frequency noted. Urinalysis sent; antibiotics per result.',
  resp: 'Cough and upper respiratory symptoms. Symptomatic treatment and safety-net advice given.',
  'resp-infection': 'Cough and upper respiratory symptoms. Symptomatic treatment and safety-net advice given.',
  'cough-cold': 'Cough and upper respiratory symptoms. Symptomatic treatment and safety-net advice given.',
  gastro: 'Diarrhoea/vomiting noted. Hydration encouraged; ORS given.',
  diarrhoea: 'Diarrhoea/vomiting noted. Hydration encouraged; ORS given.',
  pain: 'Analgesia given. Review if pain worsens or persists beyond 3 days.',
  'pain-relief': 'Analgesia given. Review if pain worsens or persists beyond 3 days.',
};

export type PhraseMap = Map<string, string>;

export function buildPhraseMap(personal: { abbreviation: string; expansion: string }[]): PhraseMap {
  const map: PhraseMap = new Map(Object.entries(SYSTEM_PHRASES));
  for (const p of personal) map.set(p.abbreviation.toLowerCase(), p.expansion);
  return map;
}

/**
 * If the text before `cursor` ends with `.<abbreviation>` present in the
 * map, return the expanded text and the new cursor position.
 */
export function expandPhraseToken(
  text: string,
  cursor: number,
  phrases: PhraseMap,
): { text: string; cursor: number } | null {
  const before = text.slice(0, cursor);
  const m = before.match(/\.([a-z0-9-]{2,24})$/i);
  if (!m) return null;
  const expansion = phrases.get(m[1].toLowerCase());
  if (!expansion) return null;
  const start = cursor - m[0].length;
  return {
    text: text.slice(0, start) + expansion + text.slice(cursor),
    cursor: start + expansion.length,
  };
}
