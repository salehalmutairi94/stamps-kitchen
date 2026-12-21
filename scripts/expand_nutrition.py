"""Extract only matching USDA records. Dry run by default."""
import argparse
import csv
from decimal import Decimal
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import urllib.request
import zipfile

BASE = Path(__file__).resolve().parents[1]
DATA = BASE / "data/nutrition/expansion"
SHA = "b80817294b8850530aaedf2e515c02593b1824f763a0ff356e5c2081643e6fd0"
NAME = "FoodData_Central_sr_legacy_food_csv_2018-04.zip"
FOODS = {
    "GARLIC_RAW": ("RAW", "Garlic, raw"),
    "ONION_RAW": ("RAW", "Onions, raw"),
    "TOMATO_RAW": ("RAW", "Tomatoes, red, ripe, raw, year round average"),
    "APPLE_RAW": ("RAW", "Apples, raw, with skin (Includes foods for USDA's Food Distribution Program)"),
    "CUCUMBER_RAW": ("RAW", "Cucumber, with peel, raw"),
    "CINNAMON_GROUND": ("AS_SOLD", "Spices, cinnamon, ground"),
    "CHICKPEAS_DRY": ("DRY", "Chickpeas (garbanzo beans, bengal gram), mature seeds, raw"),
    "OATS_DRY": ("DRY", "Oats (Includes foods for USDA's Food Distribution Program)"),
}

def require(ok, message):
    if not ok:
        raise ValueError(message)

def archive(path):
    cache = Path.home() / "Library/Caches/stamps-kitchen" / NAME
    choices = [path] if path else [cache, Path.home() / "Downloads" / NAME]
    if not path:
        for folder in [Path.home() / "Downloads", BASE / "data"]:
            choices.extend(folder.glob("**/*sr_legacy*csv*.zip"))
    for candidate in choices:
        if candidate.is_file() and candidate.stat().st_size <= 150_000_000:
            raw = candidate.read_bytes()
            if hashlib.sha256(raw).hexdigest() == SHA:
                return raw
    require(not path, "Supplied archive differs from the 003E pilot checksum")
    print("Retrieving the pinned SR Legacy CSV archive from USDA", flush=True)
    with urllib.request.urlopen("https://fdc.nal.usda.gov/fdc-datasets/" + NAME, timeout=90) as response:
        raw = response.read(150_000_001)
    require(hashlib.sha256(raw).hexdigest() == SHA, "USDA archive checksum changed. Review before importing.")
    cache.parent.mkdir(exist_ok=True, parents=True)
    cache.write_bytes(raw)
    return raw

def rows(z, name):
    matches = [key for key in z.namelist() if Path(key).name == name]
    require(len(matches) == 1, "Expected exactly one " + name)
    with z.open(matches[0]) as stream:
        yield from csv.DictReader(io.TextIOWrapper(stream, encoding="utf-8-sig", newline=""))

def extract(z):
    units = json.loads((DATA / "units.json").read_text())
    require(len(units) == len({v[0] for v in units.values()}) == 34, "Invalid nutrient mapping")
    names = {desc.casefold(): code for code, (_, desc) in FOODS.items()}
    ids = {}
    for row in rows(z, "food.csv"):
        name = row["description"].strip().casefold()
        if name in names and row["data_type"] == "sr_legacy_food":
            code = names[name]
            require(code not in ids.values() and row["fdc_id"] not in ids, "Ambiguous " + code)
            ids[row["fdc_id"]] = code
    require(set(ids.values()) == set(FOODS), "Missing exact source matches " + str(set(FOODS)-set(ids.values())))
    labels = {r["id"]:r for r in rows(z, "nutrient.csv")}
    mapped = {v[0]:k for k,v in units.items()}
    records = {}
    for row in rows(z, "food_nutrient.csv"):
        fid, nid = row["fdc_id"], row["nutrient_id"]
        if fid not in ids or nid not in mapped:
            continue
        key = fid, nid
        require(key not in records, "Duplicate source value " + str(key))
        records[key] = row
    output = []
    for fid, code in sorted(ids.items()):
        require(fid.isdecimal() and int(fid)>0, "Bad FDC ID")
        prep, desc = FOODS[code]
        for nutrient, (nid, unit) in units.items():
            row = records.get((fid,nid), {})
            raw = row.get("amount","").strip()
            if row:
                actual = labels[nid]["unit_name"].upper().replace("Μ","U")
                require(actual == unit, "Unit mismatch " + nutrient)
            amount = None
            if raw and nutrient != "VITAMIN_K":
                value = Decimal(raw)
                require(value.is_finite() and 0 <= value < 10**12 and value == value.quantize(Decimal("0.000001")), "Invalid amount")
                amount = format(value,"f")
                if "." in amount:
                    amount = amount.rstrip("0").rstrip(".")
            output.append(dict(food=code,prep=prep,ref="FDC:"+fid,nutrient=nutrient,unit=unit,amount=amount,
                description=desc,usda_nutrient_id=nid,row_id=row.get("id"),derivation=row.get("derivation_id"),
                source_amount=raw or None))
    return output

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--expected-revision", type=int, default=0)
    args = parser.parse_args()
    require(0 <= args.expected_revision < 2147483647, "Invalid previous revision")
    with zipfile.ZipFile(io.BytesIO(archive(args.archive))) as z:
        result = extract(z)
    directory = Path.home() / "stamps-kitchen-backups"
    directory.mkdir(mode=0o700,exist_ok=True)
    with tempfile.NamedTemporaryFile("w",dir=directory,prefix="014DEF-",suffix=".json",delete=False) as f:
        json.dump({"archive_sha256":SHA,"rows":result},f,indent=2)
        print("Source review file",f.name,flush=True)
    fields = ("food","prep","ref","nutrient","unit","amount")
    payload = json.dumps([{k:r[k] for k in fields} for r in result]).replace("'","''")
    sql = """BEGIN;
    DO $$ BEGIN IF current_database()<>'stamps_kitchen' OR current_user<>'sk_dev'
    THEN RAISE EXCEPTION 'Development database required'; END IF; END $$;
    """ + (DATA/"import.sql").read_text() + f"""
    INSERT INTO expansion_rows SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
    AS x(food text,prep text,ref text,nutrient text,unit text,amount numeric);
    SELECT pg_temp.publish_expansion({args.expected_revision}) AS changed_profiles;
    SELECT food,ref,prep,count(amount) AS known,count(*)-count(amount) AS unknown
    FROM expansion_rows GROUP BY food,ref,prep ORDER BY food;
    """ + ("COMMIT;" if args.apply else "ROLLBACK;")
    subprocess.run(["docker","compose","exec","-T","postgres","psql","-X","-U","sk_dev","-d","stamps_kitchen",
                    "-v","ON_ERROR_STOP=1"],input=sql,text=True,cwd=BASE,check=True)
    print("014DEF COMMITTED" if args.apply else "014DEF DRY RUN PASSED")

if __name__ == "__main__":
    main()
