import json
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8080/api/v1"


def request(path, params=None, language="en", expected=200):
    # URL-encode Arabic queries and inspect the actual HTTP response.
    url = BASE + path + ("?" + urllib.parse.urlencode(params) if params else "")
    req = urllib.request.Request(url, headers={"Accept-Language": language})
    try:
        response = urllib.request.urlopen(req, timeout=10)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        assert response.status == expected, (url, response.status, expected)
        assert response.headers.get("X-Request-ID"), url
        return json.load(response)


# Verify the three departments and their direct children.
roots = request("/grocery/categories")["items"]
assert {r["code"] for r in roots} == {"FOOD", "SNACKS_DRINKS", "HOUSEHOLD"}
food = next(r for r in roots if r["code"] == "FOOD")
children = request("/grocery/categories", {"parent_id": food["id"]})["items"]
assert any(r["code"] == "CAT_DAIRY" for r in children)
dairy = next(r for r in children if r["code"] == "CAT_DAIRY")
assert any(r["code"] == "EGG" and r["name_ar"] == "بيض" for r in request("/grocery/item-types", {"category_id": dairy["id"]})["items"])

# Check Arabic aliases, food/non-food separation and localized detail.
assert any(r["code"] == "TOMATO" for r in request("/grocery/item-types", {"q": "طماطم"})["items"])
assert any(r["code"] == "DETERGENT" and not r["is_edible"] for r in request("/grocery/item-types", {"q": "مسحوق غسيل"})["items"])
assert not request("/ingredients", {"q": "detergent"})["items"]
egg = next(r for r in request("/ingredients", {"q": "بيض"}, "ar-KW")["items"] if r["code"] == "EGG_WHOLE_RAW")
assert egg["name"] == "بيض"
assert request("/ingredients/" + egg["id"], language="en")["name"] == "Eggs"
assert request("/ingredients/00000000-0000-0000-0000-000000000000", expected=404)["code"] == "RESOURCE_NOT_FOUND"
assert len(request("/units")["items"]) >= 5

# Traverse pages without duplicate IDs; reject invalid or mismatched cursors.
params = {"limit": 7}
seen = set()
while True:
    page = request("/grocery/item-types", params)
    for row in page["items"]:
        assert row["id"] not in seen
        seen.add(row["id"])
    if not page["next_cursor"]:
        break
    params["cursor"] = page["next_cursor"]
assert len(seen) >= 113
first = request("/grocery/item-types", {"limit": 1})
assert request("/grocery/item-types", {"q": "rice", "cursor": first["next_cursor"]}, expected=422)["code"] == "INVALID_INPUT"
assert request("/grocery/item-types", {"limit": 101}, expected=422)["code"] == "INVALID_INPUT"
print(f"Catalogue smoke checks passed: {len(seen)} active item types.")
