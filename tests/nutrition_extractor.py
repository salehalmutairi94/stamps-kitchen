"""Exercise parsing with generated data. No network or development writes."""
import csv
import io
import json
from pathlib import Path
import sys
import zipfile

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"scripts"))
import expand_nutrition as e

def make(mode):
    units=json.loads((e.DATA/"units.json").read_text())
    foods=[[str(i),"sr_legacy_food",v[1]] for i,v in enumerate(e.FOODS.values(),1)]
    definitions=[[v[0],v[1]] for v in units.values()]
    values=[[i,fid,nid,"0" if nid=="1257" else "1.2"] for i,(fid,_,_) in enumerate(foods) for nid,_ in definitions if nid!="1176"]
    if mode=="duplicate":
        values.append(values[0])
    if mode=="wrong_unit":
        definitions[0][1]="MG"
    if mode=="precision":
        values[0][-1]="0.0000001"
    if mode=="missing":
        foods.pop()
    if mode=="ambiguous":
        foods.append(foods[0])
    out=io.BytesIO()
    with zipfile.ZipFile(out,"w") as z:
        for name,header,rows in [
            ("food","fdc_id,data_type,description",foods),
            ("nutrient","id,unit_name",definitions),
            ("food_nutrient","id,fdc_id,nutrient_id,amount",values)]:
            buf=io.StringIO()
            writer=csv.writer(buf)
            writer.writerow(header.split(","))
            writer.writerows(rows)
            z.writestr("test/"+name+".csv",buf.getvalue())
    with zipfile.ZipFile(out) as z:
        return e.extract(z)

result=make("ok")
assert len(result)==272
assert sum(row["amount"] is None for row in result)==16
assert sum(row["amount"]=="0" for row in result)==8
for case in ["duplicate","wrong_unit","precision","missing","ambiguous"]:
    try:
        make(case)
    except ValueError:
        continue
    raise AssertionError(case)
print("014DEF extractor checks passed")
