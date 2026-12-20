# Branch coverage before quoting · SK-DEV-013ABC

## A · Check the available evidence

The service reads existing permitted market views in a single PostgreSQL statement. It stores no results, changes no preferences and makes no external requests. Each branch needs current delivery terms. For ingredients only reviewed mappings in market_matches qualify. An exact packaged product is checked by product ID, including household supplies. Product availability does not establish dietary suitability.

## B · Request coverage

POST /api/v1/households/{id}/market-coverage with a registered session and the same household access as basket quotes. Replace the placeholders with catalogue UUIDs.

    {
      "store_ids": ["<branch UUID>"],
      "ingredient_ids": ["<dry lentils UUID>"],
      "product_ids": ["<tissues pack UUID>"]
    }

Supply 1–12 branches and 1–32 combined ingredient and product IDs. Omit either line array when unused. IDs must be unique within their array, nonzero and active. Unknown catalogue or store IDs and duplicate IDs return 422. The body limit is 16 KiB. Inaccessible households return 404.

The response includes as_of, quote_required, requested_lines and stores in request order. Each store includes store_id, name_ar, name_en, has_current_terms, covered_lines and lines. Ingredient lines precede products, each in request order. Each line identifies kind and id. The in_stock_offers count covers fresh enough prices and confirmed stock before the terms check. recent_in_stock_offers counts the subset with prices less than 24 hours old.

| Status | Interpretation |
|---|---|
| NO_ELIGIBLE_DATA | No visible current observation for this branch and target. A withdrawn source cannot restore an older snapshot. |
| STALE_PRICE | All visible prices are at least 72 hours old. |
| STOCK_UNKNOWN | No confirmed stock with a usable price and at least one uncertain stock reading. |
| OUT_OF_STOCK | All offers with usable prices report no stock. |
| MISSING_TERMS | Confirmed stock and an eligible price exist but current delivery terms are absent. |
| COVERED | At least one eligible observation and current terms exist. |

Check basket-quotes or meal-plan-previews before displaying a total. Counts refer to requested lines. The same offer can support more than one line. Coverage cannot guarantee quantities, delivery to a particular address, pack combinations, order minimums or affordability. Never interpret zero coverage as proof of market-wide unavailability.

## C · Disposable integration

The fixture asks for dry lentils, two exact lentil packs and tissues. Both branches cover three of four lines. Demo B reports a sold-out 500 g pack while Demo A has no eligible 1 kg observation. The test also checks ordering, invalid IDs, access isolation and permission withdrawal with rollback. Run validate.sh on clean main after the pantry review. No migration or live Kuwait retailer feed is included.
