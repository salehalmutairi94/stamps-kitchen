CREATE TABLE food.saved_recipes(
 user_id uuid NOT NULL REFERENCES identity.accounts(id),
 recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 saved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(user_id,recipe_id)
);
CREATE TABLE food.recipe_collections(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 owner_id uuid NOT NULL REFERENCES identity.accounts(id),
 household_id uuid REFERENCES household.households(id),
 name text NOT NULL CHECK(length(name) BETWEEN 1 AND 100 AND name ~ '[^[:space:]]' AND name !~ '[[:cntrl:]]'),
 visibility text NOT NULL CHECK(visibility IN ('PRIVATE','FAMILY')),
 tag uuid NOT NULL DEFAULT uuidv7(),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 deleted_at timestamptz,
 UNIQUE(owner_id,key_hash),
 CHECK((visibility='FAMILY')=(household_id IS NOT NULL))
);
CREATE INDEX recipe_collection_owner ON food.recipe_collections(owner_id,id) WHERE deleted_at IS NULL;
CREATE TABLE food.collection_recipes(
 collection_id uuid NOT NULL REFERENCES food.recipe_collections(id),
 recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 PRIMARY KEY(collection_id,recipe_id)
);
CREATE TABLE food.recipe_origins(
 recipe_id uuid PRIMARY KEY REFERENCES food.recipe_cards(id),
 source_version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 copied_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE food.recipe_links(
 id uuid PRIMARY KEY,
 issuer uuid NOT NULL REFERENCES identity.accounts(id),
 recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 digest bytea NOT NULL UNIQUE CHECK(octet_length(digest)=32),
 requested_expiry text,
 created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
 expires_at timestamptz NOT NULL,
 revoked_at timestamptz,
 CHECK(expires_at>created_at AND expires_at<=created_at+interval '720 hours'),
 UNIQUE(issuer,key_hash)
);
CREATE INDEX live_recipe_links ON food.recipe_links(recipe_id) WHERE revoked_at IS NULL;
REVOKE ALL ON food.saved_recipes,food.recipe_collections,food.collection_recipes,food.recipe_origins,food.recipe_links FROM PUBLIC;

-- Revoke rather than temporarily suspend links on changes of access or content.
CREATE FUNCTION food.expire_recipe_links() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 UPDATE food.recipe_links SET revoked_at=clock_timestamp() WHERE recipe_id=NEW.id AND revoked_at IS NULL;
 RETURN NEW;
END $$;
CREATE TRIGGER expire_recipe_links AFTER UPDATE OF visibility,access_tag,review_id ON food.recipe_cards
 FOR EACH ROW EXECUTE FUNCTION food.expire_recipe_links();
CREATE FUNCTION food.expire_member_links() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 UPDATE food.recipe_links l SET revoked_at=clock_timestamp() FROM food.recipe_cards c
 WHERE c.id=l.recipe_id AND c.household_id=OLD.household_id AND l.issuer=OLD.user_id AND l.revoked_at IS NULL;
 RETURN OLD;
END $$;
CREATE TRIGGER expire_member_links AFTER DELETE OR UPDATE OF role,user_id,household_id ON household.memberships
 FOR EACH ROW EXECUTE FUNCTION food.expire_member_links();

CREATE FUNCTION food.collection_visible(b food.recipe_collections,actor uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT (b).deleted_at IS NULL AND CASE WHEN (b).visibility='PRIVATE' THEN (b).owner_id=actor
 ELSE EXISTS(SELECT FROM household.memberships m WHERE m.household_id=(b).household_id
 AND m.user_id=actor AND m.role IN ('OWNER','EDITOR')) END
$$;
CREATE FUNCTION food.collection_json(b food.recipe_collections) RETURNS jsonb
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT jsonb_build_object('id',(b).id,'name',(b).name,'visibility',(b).visibility,'etag','"rc1.'||(b).tag::text||'"')
$$;

-- Rebuild from the immutable source. New methods, tags, steps and inputs
-- pass through the normal seal checks and receive fresh identifiers.
CREATE FUNCTION food.copy_recipe(actor uuid,home uuid,src uuid,new_title text) RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE dest uuid; doc jsonb;
BEGIN
 SELECT food.recipe_document(v.id)||jsonb_build_object('title',new_title,'description',v.description,
 'meal_type_ids',ARRAY(SELECT k.id FROM food.recipe_tags t JOIN food.recipe_categories k ON k.id=t.category_id
 WHERE t.version_id=v.id AND k.kind='MEAL_TYPE'),
 'cuisine_ids',ARRAY(SELECT k.id FROM food.recipe_tags t JOIN food.recipe_categories k ON k.id=t.category_id
 WHERE t.version_id=v.id AND k.kind='CUISINE')) INTO STRICT doc
 FROM food.recipe_versions v JOIN food.recipe_cards c ON c.id=v.recipe_id
 WHERE v.id=src AND food.recipe_version_visible(c,v,actor)
 AND (c.visibility='PUBLIC' OR (c.household_id=home AND c.creator_id=actor))
 AND EXISTS(SELECT FROM household.memberships WHERE user_id=actor AND household_id=home AND role IN ('OWNER','EDITOR'));
 INSERT INTO food.recipe_cards(creator_id,household_id,visibility,source)
 VALUES(actor,home,'PRIVATE','ADAPTED') RETURNING id INTO dest;
 INSERT INTO food.recipe_origins(recipe_id,source_version_id) VALUES(dest,src);
 RETURN food.append_recipe(dest,doc);
END $$;
REVOKE ALL ON FUNCTION food.expire_recipe_links(),food.expire_member_links(),
 food.collection_visible(food.recipe_collections,uuid),food.collection_json(food.recipe_collections),
 food.copy_recipe(uuid,uuid,uuid,text) FROM PUBLIC;
