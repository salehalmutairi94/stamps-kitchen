-- A publication request refers to exactly one immutable version.
CREATE TABLE food.recipe_reviews(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 prior_tag uuid NOT NULL,
 submitted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 state text NOT NULL DEFAULT 'PENDING' CHECK(state IN ('PENDING','APPROVED','REJECTED','WITHDRAWN','REVOKED')),
 decision_by text, decision_at timestamptz, reason text,
 closed_by text, closed_at timestamptz, close_reason text,
 UNIQUE(actor_id,key_hash),
 CHECK((state IN ('APPROVED','REJECTED','REVOKED')) IS NOT TRUE OR
 (decision_by IS NOT NULL AND decision_at IS NOT NULL AND reason IS NOT NULL)),
 CHECK((state IN ('WITHDRAWN','REVOKED'))=(closed_at IS NOT NULL))
);
CREATE UNIQUE INDEX recipe_single_review ON food.recipe_reviews(recipe_id) WHERE state IN ('PENDING','APPROVED');
ALTER TABLE food.recipe_cards
 ADD COLUMN access_tag uuid,
 ADD COLUMN shared_from integer NOT NULL DEFAULT 1 CHECK(shared_from>0),
 ADD COLUMN review_id uuid REFERENCES food.recipe_reviews(id);
CREATE TABLE food.recipe_visibility_log(
 id uuid PRIMARY KEY DEFAULT uuidv7(), recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id), version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 old_visibility text NOT NULL, new_visibility text NOT NULL, changed_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
REVOKE ALL ON food.recipe_reviews,food.recipe_visibility_log FROM PUBLIC;

CREATE OR REPLACE FUNCTION food.recipe_visible(c food.recipe_cards, actor uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT CASE WHEN (c).visibility='PUBLIC' THEN
 (c).source='SK_EDITORIAL' OR ((c).source='COMMUNITY' AND EXISTS(
 SELECT FROM food.recipe_reviews r JOIN food.recipe_versions v ON v.id=r.version_id
 WHERE r.id=(c).review_id AND r.recipe_id=(c).id AND v.recipe_id=(c).id AND r.state='APPROVED'
 AND v.sealed_at IS NOT NULL AND NOT EXISTS(SELECT FROM food.recipe_versions newer
 WHERE newer.recipe_id=v.recipe_id AND newer.sealed_at IS NOT NULL AND newer.version_number>v.version_number)))
 ELSE ((c).visibility='FAMILY' OR (c).creator_id=actor) AND EXISTS(
 SELECT FROM household.memberships m WHERE m.household_id=(c).household_id AND m.user_id=actor
 AND m.role IN ('OWNER','EDITOR')) END
$$;
CREATE FUNCTION food.recipe_version_visible(c food.recipe_cards,v food.recipe_versions,actor uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT (v).recipe_id=(c).id AND (v).sealed_at IS NOT NULL AND food.recipe_visible(c,actor)
 AND CASE WHEN (c).visibility='PUBLIC' AND (c).source='COMMUNITY' THEN
 EXISTS(SELECT FROM food.recipe_reviews WHERE id=(c).review_id AND version_id=(v).id AND state='APPROVED')
 WHEN (c).visibility='FAMILY' THEN (v).version_number>=(c).shared_from OR (c).creator_id=actor
 ELSE true END
$$;
CREATE OR REPLACE VIEW food.v_recipe_summaries AS
SELECT c.id,c.source,c.visibility,c.creator_id,c.household_id,v.id AS version_id,v.title,v.language,
 jsonb_build_object('id',c.id,'source',c.source,'title',v.title,'visibility',c.visibility,
 'version_id',v.id,'lifecycle_status',CASE r.state WHEN 'PENDING' THEN 'PENDING_REVIEW'
 WHEN 'APPROVED' THEN 'PUBLISHED' WHEN 'REJECTED' THEN 'REJECTED' WHEN 'REVOKED' THEN 'REVOKED'
 ELSE 'SEALED' END) AS summary
FROM food.recipe_cards c LEFT JOIN food.recipe_reviews r ON c.review_id=r.id
CROSS JOIN LATERAL (SELECT id,title,language FROM food.recipe_versions
 WHERE recipe_id=c.id AND sealed_at IS NOT NULL ORDER BY version_number DESC LIMIT 1) v;

-- Block appending a new version while a public decision is in force.
CREATE FUNCTION food.check_recipe_seal() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE card food.recipe_cards;
BEGIN
 SELECT * INTO STRICT card FROM food.recipe_cards WHERE id=NEW.recipe_id FOR UPDATE;
 IF card.source='COMMUNITY' THEN
  IF card.visibility='PUBLIC' OR EXISTS(SELECT FROM food.recipe_reviews WHERE id=card.review_id AND state='PENDING')
  THEN RAISE EXCEPTION 'Withdraw before editing' USING ERRCODE='23514'; END IF;
  UPDATE food.recipe_cards SET access_tag=NULL,review_id=NULL WHERE id=NEW.recipe_id;
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER lifecycle_seal AFTER UPDATE OF sealed_at ON food.recipe_versions
 FOR EACH ROW WHEN (NEW.sealed_at IS NOT NULL) EXECUTE FUNCTION food.check_recipe_seal();

-- Development operator only. The caller cannot choose the recorded database principal.
CREATE FUNCTION food.review_recipe(ticket uuid, action text, explanation text) RETURNS void
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE card food.recipe_cards; item food.recipe_reviews; rid uuid;
BEGIN
 IF session_user IS DISTINCT FROM (SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname=current_database())
 THEN RAISE EXCEPTION 'Database owner required' USING ERRCODE='42501'; END IF;
 IF action IS NULL OR action NOT IN ('APPROVE','REJECT','REVOKE') OR explanation IS NULL
 OR explanation !~ '[^[:space:]]' OR length(explanation)>1000 THEN RAISE EXCEPTION 'Action and reason required'; END IF;
 SELECT recipe_id INTO STRICT rid FROM food.recipe_reviews WHERE id=ticket;
 SELECT * INTO STRICT card FROM food.recipe_cards WHERE id=rid FOR UPDATE;
 SELECT * INTO STRICT item FROM food.recipe_reviews WHERE id=ticket FOR UPDATE;
 IF card.review_id IS DISTINCT FROM ticket OR card.source<>'COMMUNITY'
 OR item.actor_id IS DISTINCT FROM card.creator_id OR item.version_id IS DISTINCT FROM
 (SELECT version_id FROM food.v_recipe_summaries WHERE id=rid)
 THEN RAISE EXCEPTION 'Stale ticket'; END IF;
 IF action='REVOKE' THEN
  IF item.state<>'APPROVED' OR card.visibility<>'PUBLIC' THEN RAISE EXCEPTION 'Not approved'; END IF;
  UPDATE food.recipe_reviews SET state='REVOKED',closed_at=clock_timestamp(),closed_by=session_user,close_reason=explanation WHERE id=ticket;
  UPDATE food.recipe_cards SET visibility='PRIVATE',access_tag=uuidv7() WHERE id=rid;
 ELSE
  IF item.state<>'PENDING' OR card.visibility='PUBLIC' THEN RAISE EXCEPTION 'Not pending'; END IF;
  IF action='APPROVE' AND (NOT EXISTS(SELECT FROM identity.accounts a JOIN household.memberships m ON m.user_id=a.id
    WHERE a.id=card.creator_id AND a.disabled_at IS NULL AND a.verified_at IS NOT NULL
    AND m.household_id=card.household_id AND m.role='OWNER')
    OR EXISTS(SELECT FROM food.v_recipe_method_checks WHERE version_id=item.version_id AND NOT(valid_inputs AND valid_steps AND valid_tools)))
  THEN RAISE EXCEPTION 'Eligibility changed'; END IF;
  UPDATE food.recipe_reviews SET state=CASE WHEN action='APPROVE' THEN 'APPROVED' ELSE 'REJECTED' END,
   decision_by=session_user,decision_at=clock_timestamp(),reason=explanation WHERE id=ticket;
  UPDATE food.recipe_cards SET visibility=CASE WHEN action='APPROVE' THEN 'PUBLIC' ELSE visibility END,access_tag=uuidv7() WHERE id=rid;
 END IF;
END $$;
REVOKE ALL ON FUNCTION food.recipe_version_visible(food.recipe_cards,food.recipe_versions,uuid),
 food.check_recipe_seal(),food.review_recipe(uuid,text,text) FROM PUBLIC;
