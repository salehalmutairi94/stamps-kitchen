LOCK TABLE identity.password_resets IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM identity.password_resets WHERE expires_at>clock_timestamp()) THEN
   RAISE EXCEPTION 'Live recovery challenges exist';
 END IF;
END $$;
DROP TRIGGER invalidate_reset_account ON identity.accounts;
DROP TRIGGER invalidate_reset_password ON identity.passwords;
DROP FUNCTION identity.invalidate_reset();
DROP TABLE identity.password_resets;
