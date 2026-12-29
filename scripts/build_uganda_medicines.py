#!/usr/bin/env python3
"""Build the curated Uganda medicines reference dataset.

Reads the intermediate NDR extraction from `scripts/parse_uganda_ndr.py`
and the curated essential-medicine specs in `uganda_medicines_spec.py`,
then emits a `droryx-reference-dataset` JSON manifest for
`references.sqlite` plus a selection report.

Usage:
    python3 scripts/parse_uganda_ndr.py
    python3 scripts/build_uganda_medicines.py
"""

import json
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uganda_medicines_spec import DOSE_RULES, FDC_SPECS, INN_SPECS  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
CURATED = REPO / "references/curated"
EXTRACTED = CURATED / "uganda-ndr-extracted.json"
OUT = CURATED / "uganda-medicines-2024-curated.json"
REPORT = CURATED / "uganda-medicines-report.json"

MAX_PER_INN = 3
MAX_PER_FDC = 3

SALT_WORDS = (
    "TRIHYDRATE", "DIHYDRATE", "MONOHYDRATE", "HYDRATE", "ANHYDROUS",
    "SODIUM", "POTASSIUM", "CALCIUM", "MAGNESIUM", "HYDROCHLORIDE",
    "HYDROCHLORID", "SULFATE", "SULPHATE", "FUMARATE", "MALEATE",
    "BESILATE", "BESYLATE", "ACETATE", "CITRATE", "TARTRATE", "SUCCINATE",
    "PHOSPHATE", "NITRATE", "CHLORIDE", "BICARBONATE", "CARBONATE",
    "DIETHYLAMINE", "MEGLUMINE", "ARGININE", "LYSINATE", "BENZOATE",
    "SALICYLATE", "IODIDE", "BROMIDE", "OXIDE", "HYDROXIDE", "GLUCONATE",
    "LACTATE", "PALMITATE", "STEARATE", "SULFOSALICYLATE", "EDETATE",
    "DISOPROXIL", "AXETIL", "PROXETIL", "PIVOXIL", "ESCITIL",
    "ALFA", "BETA", "GAMMA", "SR", "XR", "ER", "CR", "MR", "TR", "EC",
    "FOR", "INJECTION", "ORAL", "SOLID", "LIQUID", "PARENTERAL", "TOPICAL",
    "EXTERNAL", "ORDINARY", "FILM", "COATED", "TABLETS", "CAPSULES",
    "SYRUPS", "SUSPENSION", "SUSPENSIONS", "DROPS", "VIALS", "AMPOULES",
    "SACHETS", "POWDERS", "GRANULES", "CREAMS", "OINTMENT", "GELS",
    "AND", "PLUS", "WITH", "BP", "USP", "PH", "EUR", "PAEDIATRIC",
    "ADULT", "CHILDREN", "INFANT", "SYRUP", "TABLET", "CAPSULE",
)

UNIT_RE = re.compile(
    r"(\d+(?:\.\d+)?)\s*(MCG|µG|UG|MG|G|IU|I\.U|W/V|W/W|%|ML|MMOL)?",
    re.IGNORECASE,
)


def slug(text: str) -> str:
    out = re.sub(r"[^a-z0-9]+", "-", text.strip().lower()).strip("-")
    return out


def compact(text: str) -> str:
    return re.sub(r"[^A-Z0-9+]", "", text.upper())


def form_info(raw: str) -> tuple[str, str]:
    """Normalise the Excel dosage-form cell into (dosageForm, route)."""
    f = raw.upper().replace("FILM-", " ").replace("PRE- ", "PRE")
    f = re.sub(r"\s+", " ", f).strip()
    if "OPHTHALMIC" in f or "EYE" in f:
        return ("eye drops" if "DROPS" in f else "eye ointment", "ophthalmic")
    if "OTIC" in f or "EAR" in f:
        return ("ear drops", "otic")
    if "NASAL" in f:
        return ("nasal spray/drops", "nasal")
    if "INHALATION" in f or "INHALER" in f or "AEROSOL" in f:
        return ("inhaler", "inhalation")
    if "IMPLANT" in f:
        return ("implant", "implantation")
    if "VAGINAL" in f:
        return ("vaginal preparation", "vaginal")
    if "RECTAL" in f or "SUPPOSITOR" in f:
        return ("suppository", "rectal")
    if "TRANSDERMAL" in f or "PATCH" in f:
        return ("transdermal patch", "transdermal")
    if "PARENTERAL" in f or "INJECTION" in f or "IV " in f or "IM " in f:
        if "PRE-FILLED PEN" in f or "PEN" in f:
            return ("injection pen", "SC")
        if "PRE-FILLED SYRINGE" in f or "SYRINGE" in f:
            return ("prefilled syringe", "injection")
        return ("injection", "injection")
    if "TOPICAL" in f or "EXTERNAL" in f:
        if "CREAM" in f:
            return ("cream", "topical")
        if "OINTMENT" in f:
            return ("ointment", "topical")
        if "GEL" in f:
            return ("gel", "topical")
        if "SPRAY" in f:
            return ("spray", "topical")
        if "LOTION" in f:
            return ("lotion", "topical")
        return ("topical preparation", "topical")
    if "ORAL LIQUID" in f or "SYRUP" in f:
        if "SUSPENSION" in f or "DRY" in f:
            return ("oral suspension", "oral")
        if "DROPS" in f:
            return ("oral drops", "oral")
        return ("syrup", "oral")
    if "ORAL SOLID" in f or "TABLET" in f or "CAPSULE" in f:
        if "CHEWABLE" in f:
            return ("chewable tablet", "oral")
        if "DISPERSIBLE" in f:
            return ("dispersible tablet", "oral")
        if "RETARD" in f or "SUSTAINED" in f or "SLOW" in f:
            return ("modified-release tablet", "oral")
        if "CAPSULE" in f:
            return ("capsule", "oral")
        if "TABLET" in f:
            return ("tablet", "oral")
        return ("oral solid", "oral")
    if "POWDER" in f or "GRANULE" in f or "SACHET" in f:
        return ("oral powder/sachet", "oral")
    return ("", "")


def clean_brand(brand: str, dosage_form: str) -> str:
    b = re.sub(r"\s+", " ", brand.upper()).strip(" .,/-")
    # Strip trailing form words that Excel sometimes appends to brand names.
    b = re.sub(
        r"\s+(TABLETS?|CAPSULES?|SYRUP|SUSPENSION|CREAM|OINTMENT|GEL|INJECTION|"
        r"DROPS|POWDER|SACHETS?|LINCTUS|SPRAY|SOLUTION|COATED|SR|XR|ER|CR|MR|EC|"
        r"BP|USP|MG\s*\+\s*MG|MG)$",
        "",
        b,
    ).strip(" .,/-")
    if not b:
        return brand.strip()
    # Normalise ALL CAPS to title case for display while preserving acronyms.
    return b.title() if len(b) > 3 else b


def parse_strength(text: str, expected_parts: int | None = None) -> list[tuple[float, str]]:
    upper = text.upper().replace(" ", "")
    parts = re.split(r"\+|&", upper)
    # Excel often writes combination strengths as "40MG/12.5MG" instead of
    # "40MG + 12.5MG". Split on "/" only when it separates two doses (not a
    # per-volume expression like "2MG/5ML").
    if expected_parts and expected_parts > 1 and len(parts) == 1:
        slash = re.split(r"/(?=\d)", upper)
        if len(slash) == expected_parts and not any("ML" in p for p in slash):
            parts = slash
    out = []
    for part in parts:
        m = UNIT_RE.search(part)
        if not m:
            continue
        amount = float(m.group(1))
        unit = (m.group(2) or "mg").lower()
        if unit in {"µg", "ug"}:
            unit = "mcg"
        elif unit in {"i.u"}:
            unit = "IU"
        elif unit in {"w/v", "w/w", "%", "ml"}:
            unit = "%" if "%" in part or "W/" in part else "mg/ml"
        elif unit == "g" and "W/" in part:
            unit = "%"
        elif unit == "g" and "/ML" in part:
            unit = "g/ml"
        elif "/ML" in part:
            unit = f"{unit}/ml"
        out.append((amount, unit))
    return out


# Build alias lookup: compact alias -> canonical INN, longest first.
ALIASES: list[tuple[str, str]] = []
for inn, _atc, _aware, keys in INN_SPECS:
    for key in keys:
        ALIASES.append((compact(key), inn))
ALIASES.sort(key=lambda item: -len(item[0]))

BY_INN = {inn: (atc, aware) for inn, atc, aware, _ in INN_SPECS}


SALT_SUFFIXES = tuple(sorted(SALT_WORDS, key=len, reverse=True))


def match_segment(seg: str) -> list[str]:
    """Return canonical INNs identified in one '+'-separated generic segment.

    Consumes the earliest/longest matching aliases first, then checks that the
    unmatched remainder consists only of salt/excipient words. Matching active
    ingredients before stripping salt suffixes keeps names that merely end in
    a salt word (ARTEMETHER, MAGNESIUM SULFATE, FERROUS FUMARATE) intact.
    """
    core = compact(seg)
    if not core or core == "MULTIINGREDIENT":
        return []
    found: list[str] = []
    while core:
        best: tuple[int, int, str, str] | None = None  # (start, -len, alias, inn)
        for alias, inn in ALIASES:
            pos = core.find(alias)
            if pos >= 0 and (best is None or (pos, -len(alias)) < (best[0], best[1])):
                best = (pos, -len(alias), alias, inn)
        if best is None:
            break
        pos, _neg_len, alias, inn = best
        if inn not in found:
            found.append(inn)
        core = core[:pos] + core[pos + len(alias) :]
    # Whatever is left must be salt/excipient noise (e.g. TRIHYDRATE).
    for salt in SALT_SUFFIXES:
        core = core.replace(salt, "")
    if not found or len(core) > 4:
        return []
    return found


def co_trimoxazole_composition(strength: str) -> list[tuple[str, float, str]] | None:
    vals = parse_strength(strength)
    if not vals:
        return None
    amount, unit = vals[0]
    if "/5ML" in strength.upper():
        # 240 mg/5 ml = 200 mg SMX + 40 mg TMP per 5 ml
        ratio = 5.0
    else:
        ratio = 5.0
    smx = amount * ratio / (ratio + 1)
    tmp = amount / (ratio + 1)
    return [("sulfamethoxazole", smx, unit), ("trimethoprim", tmp, unit)]


def identify(generic: str, strength: str) -> tuple[list[tuple[str, float, str]], list[str]] | None:
    """Map one NDR row to ([(inn, amount, unit)], [matched INNs])."""
    g = generic.upper().replace(" AND ", "+").replace(" & ", "+")
    compact_g = compact(g)
    if "ORALREHYDRATIONSALT" in compact_g and len(re.split(r"[+/]", g)) == 1:
        amounts = parse_strength(strength, expected_parts=1)
        if amounts:
            return [("prequalified ORS", amounts[0][0], amounts[0][1])], ["prequalified ORS"]
        if strength.upper().strip() in {"N/A", "NA", ""}:
            return [("prequalified ORS", 20.5, "g")], ["prequalified ORS"]
    if "COTRIMOXAZOLE" in compact_g and "SULFAMETHOXAZOLE" not in compact_g:
        comp = co_trimoxazole_composition(strength)
        if comp:
            return comp, ["sulfamethoxazole", "trimethoprim"]
    segs = [s for s in re.split(r"[+/]", g) if s.strip()]
    amounts = parse_strength(strength, expected_parts=len(segs))
    if not segs or not amounts:
        return None
    inns: list[str] = []
    for seg in segs:
        matched = match_segment(seg)
        if not matched:
            return None
        for inn in matched:
            if inn not in inns:
                inns.append(inn)
    if len(amounts) != len(segs):
        if len(segs) == 1:
            amounts = amounts[:1]
        elif len(amounts) == 1 and len(segs) > 1:
            # Single total strength on a combination product: skip, do not guess.
            return None
        else:
            return None
    comp: list[tuple[str, float, str]] = []
    for seg, (amount, unit) in zip(segs, amounts):
        matched = match_segment(seg)
        if not matched:
            return None
        for inn in matched:
            comp.append((inn, amount, unit))
    # Deduplicate (shared aliases such as COTRIMOXAZOLE).
    seen = set()
    dedup = []
    for inn, amount, unit in comp:
        if inn not in seen:
            seen.add(inn)
            dedup.append((inn, amount, unit))
    return dedup, inns


def product_rank(row: dict, form: str, comp: list) -> tuple:
    """Prefer clean single-ingredient oral/injection products with real strengths."""
    oral = 0 if form in {"tablet", "capsule", "oral suspension", "syrup", "injection"} else 1
    local = 0 if row.get("country") in {"UGANDA", "KENYA", "INDIA"} else 1
    brand_len = len(row["brand"])
    return (oral, local, -len(comp), brand_len, row["nda"])


def main() -> None:
    if not EXTRACTED.exists():
        raise SystemExit(f"Run scripts/parse_uganda_ndr.py first ({EXTRACTED} missing)")
    rows = json.loads(EXTRACTED.read_text())

    by_inn: dict[str, list[dict]] = defaultdict(list)
    by_fdc: dict[str, list[dict]] = defaultdict(list)
    skipped = defaultdict(int)
    seen_products: set[str] = set()

    for row in rows:
        brand = row.get("brand", "").strip()
        generic = row.get("generic", "").strip()
        strength = row.get("strength", "").strip()
        nda = row.get("nda", "").strip()
        if not (brand and generic and strength and nda) or "MULTI-INGREDIENT" in generic.upper():
            skipped["missing_fields"] += 1
            continue
        form, route = form_info(row.get("form", ""))
        if not form:
            skipped["unknown_form"] += 1
            continue
        parsed = identify(generic, strength)
        if not parsed:
            skipped["unmapped_generic_or_strength"] += 1
            continue
        comp, inns = parsed
        if "prequalified ORS" in inns and strength.strip().upper() == "N/A":
            strength = "WHO ORS FORMULA 20.5G"
        name = clean_brand(brand, form)
        synonyms = list(dict.fromkeys(
            [brand.strip(), generic.strip(), name, nda]
        ))
        product = {
            "id": f"prod:nda:{nda}",
            "displayName": name,
            "dosageForm": form,
            "route": route,
            "strengthText": re.sub(r"\s+", " ", strength.strip().upper()),
            "ingredients": [
                {"ingredientId": f"ing:{slug(inn)}", "amount": amount, "unit": unit}
                for inn, amount, unit in comp
            ],
            "synonyms": synonyms,
        }
        pid = product["id"]
        if pid in seen_products:
            continue
        seen_products.add(pid)
        entry = (product_rank(row, form, comp), product, row)
        for inn in inns:
            by_inn[inn].append(entry)
        key = " | ".join(sorted(inns))
        by_fdc[key].append(entry)

    selected: dict[str, dict] = {}
    # Select FDC products first so combinations are included even when an
    # ingredient's single-product quota is already full.
    for fdc_name, inn_tuple in FDC_SPECS:
        key = " | ".join(sorted(inn_tuple))
        candidates = sorted(by_fdc.get(key, []), key=lambda e: e[0])
        for _rank, product, row in candidates[:MAX_PER_FDC]:
            selected[product["id"]] = product
    for inn in BY_INN:
        candidates = sorted(by_inn.get(inn, []), key=lambda e: e[0])
        for _rank, product, row in candidates[:MAX_PER_INN]:
            selected[product["id"]] = product

    products = sorted(selected.values(), key=lambda p: p["id"])
    used_inns = {
        comp["ingredientId"].removeprefix("ing:")
        for p in products
        for comp in p["ingredients"]
    }
    ingredients = [
        {
            "id": f"ing:{slug(inn)}",
            "inn": inn,
            "atc": atc,
            "awareClass": aware,
            "synonyms": [k.replace(" ", "").lower() for k in keys],
        }
        for inn, atc, aware, keys in INN_SPECS
        if slug(inn) in used_inns
    ]

    rules = []
    for r in DOSE_RULES:
        (
            suffix, inn, indication, icd10_prefix, age_min, age_max,
            w_min, w_max, fixed, unit, mg_per_kg, doses_per_day,
            frequency, duration, route, max_single, max_daily,
            max_mg_per_kg_day, min_age_warning, severity,
            instructions, source,
        ) = r
        if slug(inn) not in used_inns:
            continue
        rules.append({
            "id": f"med-rule:{slug(inn)}:{suffix}",
            "ingredientId": f"ing:{slug(inn)}",
            "indication": indication,
            "icd10Prefix": icd10_prefix,
            "ageMinMonths": age_min,
            "ageMaxMonths": age_max,
            "weightMinKg": w_min,
            "weightMaxKg": w_max,
            "fixedDose": fixed,
            "doseUnit": unit,
            "mgPerKg": mg_per_kg,
            "dosesPerDay": doses_per_day,
            "frequency": frequency,
            "durationDays": duration,
            "route": route,
            "maxSingleDose": max_single,
            "maxDailyDose": max_daily,
            "maxMgPerKgDay": max_mg_per_kg_day,
            "minAgeWarningMonths": min_age_warning,
            "severity": severity,
            "instructions": instructions,
            "source": source,
            "validationStatus": "SOURCED",
        })

    forms = sorted({p["dosageForm"] for p in products if p["dosageForm"]})
    routes = sorted({p["route"] for p in products if p["route"]})
    frequencies = sorted({r["frequency"] for r in rules})
    terms = (
        [{"kind": "dosageForm", "code": f, "display": f} for f in forms]
        + [{"kind": "route", "code": r, "display": r} for r in routes]
        + [{"kind": "frequency", "code": f, "display": f} for f in frequencies]
    )

    dataset = {
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "uganda_medicines",
        "source": (
            "National Drug Register of Uganda - Human Medicines (June 2024); "
            "Essential Medicines and Health Supplies List for Uganda (EMHSLU 2023); "
            "WHO AWaRe Classification 2021; WHO AWaRe Antibiotic Book 2022 "
            "(corrigendum April 2024); Uganda Clinical Guidelines 2023"
        ),
        "version": "2024.06",
        "releaseDate": "2024-06",
        "license": (
            "National Drug Authority of Uganda register data (public register); "
            "WHO ATC/WHO EML/WHO AWaRe with attribution. Not a substitute for "
            "the registered product label or clinician judgement."
        ),
        "ingredients": ingredients,
        "medicineProducts": products,
        "doseTemplates": rules,
        "terms": terms,
    }
    OUT.write_text(json.dumps(dataset, indent=1, ensure_ascii=False) + "\n")

    report = {
        "ndrRecords": len(rows),
        "selectedProducts": len(products),
        "selectedIngredients": len(ingredients),
        "doseTemplates": len(rules),
        "skipped": dict(skipped),
        "innsWithoutProducts": sorted(inn for inn in BY_INN if not by_inn.get(inn)),
        "fdcCounts": {
            name: min(len(by_fdc.get(" | ".join(sorted(inns)), [])), MAX_PER_FDC)
            for name, inns in FDC_SPECS
        },
    }
    REPORT.write_text(json.dumps(report, indent=1) + "\n")
    print(f"Selected {len(products)} products, {len(ingredients)} INNs, {len(rules)} dose rules")
    print(f"Skipped: {dict(skipped)}")
    print(f"INNs with no NDR match: {len(report['innsWithoutProducts'])}")


if __name__ == "__main__":
    main()
