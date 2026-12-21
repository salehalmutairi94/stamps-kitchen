-- One snapshot for trial discovery, permissions, provenance and calculation.
WITH target AS (
 SELECT id FROM food.v_active_ingredients WHERE id=$1::uuid
), available AS MATERIALIZED (
 SELECT t.id,t.method_code,t.revision,
 jsonb_build_object('trial_id',t.id,'method',t.method_code,'revision',t.revision,
 'profile_id',p.id,'profile_revision',p.revision,'preparation_state',i.preparation_state,
 'profile_source',ps.code,'profile_version',ps.source_version,'profile_record',p.source_record_reference,
 'trial_source',s.code,'trial_version',s.source_version,'trial_record',t.source_ref) AS meta
 FROM target a JOIN food.ingredients i ON i.id=a.id
 JOIN nutrition.v_eligible_profiles p ON p.ingredient_id=i.id
 JOIN nutrition.data_sources ps ON ps.id=p.source_id
 JOIN food.units b ON b.id=p.basis_unit_id
 JOIN nutrition.cooking_trials t ON t.profile_id=p.id
 JOIN nutrition.data_sources s ON s.id=t.source_id
 WHERE i.preparation_state IN ('RAW','DRY') AND i.measurement_basis='EDIBLE_WEIGHT'
 AND b.code='G' AND p.basis_quantity=100 AND s.storage_allowed AND s.reuse_allowed
 AND s.verified_at<=now() AND s.retention_days IS NULL
 AND ($2::uuid IS NULL OR t.id=$2)
), requested AS MATERIALIZED (
 SELECT * FROM available WHERE id=$2
)
SELECT jsonb_build_object('ingredient_id',a.id,'trials',COALESCE(
 (SELECT jsonb_agg(meta ORDER BY method_code,revision DESC,id) FROM available),'[]'::jsonb))::text
FROM target a WHERE $2 IS NULL
UNION ALL
SELECT jsonb_build_object('ingredient_id',$1,'trial',r.meta,'input_state',$4::text,
 'raw_g',trim_scale(q.rg)::text,'cooked_g',trim_scale(q.cg)::text,
 'mass_delta_g',trim_scale(q.dm)::text,'water_delta_g',trim_scale(q.dw)::text,
 'nutrients',q.items)::text
FROM requested r CROSS JOIN LATERAL (
 SELECT max(raw_g) rg,max(cooked_g) cg,max(mass_delta_g) dm,max(water_delta_g) dw,
 jsonb_agg(jsonb_build_object('code',nutrient,'unit',unit,'coverage',coverage,
 'total',trim_scale(total)::text,'per_100g',trim_scale(per_100g)::text) ORDER BY nutrient) items
 FROM nutrition.cooking_estimate(r.id,$3::text::numeric,$4::text)
) q WHERE q.rg>0 AND q.cg>0
