"""Read-only HTTP checks for the exact local pilot; Python standard library only."""
import json
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen
from uuid import UUID

BASE = 'http://127.0.0.1:8080/api/v1'


def request(path, status=200, payload=None, raw=None, headers=None):
    # Never send credentials or use a remote endpoint.
    h = {'Accept': 'application/json'}
    if headers:
        h.update(headers)
    if payload is not None:
        raw = json.dumps(payload).encode()
        h.setdefault('Content-Type', 'application/json')
    req = Request(BASE + path, data=raw, headers=h)
    try:
        response = urlopen(req, timeout=12)
    except HTTPError as exc:
        response = exc
    with response:
        actual = response.status
        body = json.loads(response.read())
        assert actual == status, (path, status, actual, body)
        if status != 200:
            assert response.headers.get_content_type() == 'application/problem+json', path
            assert body['status'] == actual and body['code'], body
            assert str(UUID(response.headers['X-Request-ID'])) == body['request_id'], body
        return body, response.headers


def get(path, **params):
    query = urlencode(params)
    return request(path + ('?' + query if query else ''))[0]


def main():
    units = {item['code']: item['id'] for item in get('/units', limit=100)['items']}
    ingredients = {item['code']: item['id'] for item in get('/ingredients', limit=100)['items']}
    assert {'G', 'KG', 'ML', 'KCAL'} <= units.keys(), units
    assert 'BANANA_RAW' in ingredients, ingredients
    print('PASS: existing units and ingredients lookup')

    # Walk all pages and validate the strict LookupPage response.
    first = get('/nutrients', limit=7)
    assert set(first) == {'items', 'next_cursor'} and first['next_cursor'], first
    page = first
    codes = []
    for _ in range(20):
        for item in page['items']:
            assert set(item) == {'id', 'code', 'name'}, item
            UUID(item['id'])
            assert item['name'], item
            codes.append(item['code'])
        if page['next_cursor'] is None:
            break
        page = get('/nutrients', limit=7, cursor=page['next_cursor'])
    else:
        raise AssertionError('Pagination did not terminate')
    assert len(codes) == len(set(codes)) == 34, codes
    assert {'ENERGY_KCAL', 'PROTEIN', 'VITAMIN_B7'} <= set(codes), codes
    assert 'PROTEIN' in {item['code'] for item in get('/nutrients', q='protein')['items']}
    ar, headers = request('/nutrients?' + urlencode({'q': 'protein'}), headers={'Accept-Language': 'ar-KW'})
    assert headers['Content-Language'] == 'ar', headers
    assert any(item['code'] == 'PROTEIN' and any('\u0600' <= c <= '\u06ff' for c in item['name']) for item in ar['items']), ar
    for params in ({'limit': 0}, {'limit': 101}, {'cursor': '!'}, {'q': 'iron', 'cursor': first['next_cursor']}, {'extra': 1}):
        request('/nutrients?' + urlencode(params), status=422)
    request('/nutrients?' + urlencode({'cursor': first['next_cursor']}), status=422, headers={'Accept-Language': 'ar'})
    print('PASS: nutrient pagination, search, Arabic localization and invalid cursors')

    path = '/units/convert'
    normal = {'ingredient_id': ingredients['BANANA_RAW'], 'quantity': '1000',
              'from_unit_id': units['G'], 'to_unit_id': units['KG']}
    converted, headers = request(path, payload=normal)
    assert converted == {'quantity': '1', 'unit_id': units['KG'], 'source_reference': 'SK:STANDARD_UNIT_FACTORS:v1', 'estimated': False}, converted
    UUID(headers['X-Request-ID'])
    reverse, _ = request(path, payload={**normal, 'quantity': '0.125', 'from_unit_id': units['KG'], 'to_unit_id': units['G']})
    assert reverse['quantity'] == '125', reverse
    zero, _ = request(path, payload={**normal, 'quantity': '0'})
    assert zero['quantity'] == '0', zero
    print('PASS: standard exact conversions and explicit zero')

    for quantity in ('-1', '1e3', '0.0000001', '1000000000000', 1000):
        request(path, status=422, payload={**normal, 'quantity': quantity})
    request(path, status=422, payload={**normal, 'unexpected': True})
    request(path, status=422, payload={**normal, 'ingredient_id': 'invalid'})
    missing, _ = request(path, status=404, payload={**normal, 'ingredient_id': '00000000-0000-0000-0000-000000000000'})
    assert missing['code'] == 'RESOURCE_NOT_FOUND', missing
    cross, _ = request(path, status=422, payload={**normal, 'from_unit_id': units['ML']})
    assert cross['code'] == 'CONVERSION_UNAVAILABLE', cross
    energy, _ = request(path, status=422, payload={**normal, 'from_unit_id': units['KCAL']})
    assert energy['code'] == 'INCOMPATIBLE_UNIT', energy
    request(path, status=400, raw=b'{', headers={'Content-Type': 'application/json'})
    request(path, status=415, raw=b'{}', headers={'Content-Type': 'text/plain'})
    request(path, status=413, raw=b' ' * 5000, headers={'Content-Type': 'application/json'})
    print('PASS: invalid requests, unavailable rules, incompatible units and body limits')

    # Neither an anonymous request nor a fabricated token may run nutrition calculations.
    path = '/nutrition/calculate'
    payload = {'ingredients': [{'ingredient_id': ingredients['BANANA_RAW'], 'quantity': '100', 'unit_id': units['G']}], 'servings': '1'}
    for headers in ({}, {'Authorization': 'Bearer not-a-real-session'}):
        body, _ = request(path, status=503, payload=payload, headers=headers)
        assert body['code'] == 'SERVICE_UNAVAILABLE', body
    print('PASS: nutrition calculation fails closed even with a fabricated bearer token')
    print('ALL 003F HTTP SMOKE CHECKS PASSED')


if __name__ == '__main__':
    main()
