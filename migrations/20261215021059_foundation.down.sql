-- Removes the empty foundational schemas.
-- RESTRICT prevents removal if dependent objects exist.

DROP SCHEMA platform RESTRICT;
DROP SCHEMA commerce RESTRICT;
DROP SCHEMA ai RESTRICT;
DROP SCHEMA community RESTRICT;
DROP SCHEMA shopping RESTRICT;
DROP SCHEMA planning RESTRICT;
DROP SCHEMA grocery RESTRICT;
DROP SCHEMA recipe RESTRICT;
DROP SCHEMA kitchen RESTRICT;
DROP SCHEMA food RESTRICT;
DROP SCHEMA household RESTRICT;
DROP SCHEMA identity RESTRICT;-- Add down migration script here
