-- SQLx supplies the surrounding transaction. Never remove populated tables.
LOCK TABLE household.households, household.memberships, household.invitations IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM household.households) OR EXISTS (SELECT FROM household.memberships)
        OR EXISTS (SELECT FROM household.invitations) THEN
        RAISE EXCEPTION 'Household data exists. Refusing rollback.';
    END IF;
END $$;
DROP VIEW household.v_active_memberships;
ALTER TABLE household.households DROP CONSTRAINT household_owner_membership;
DROP TABLE household.invitations;
DROP TABLE household.memberships;
DROP TABLE household.households;
DROP FUNCTION household.guard_invitation();
DROP FUNCTION household.guard_membership();
DROP FUNCTION household.update_household();
