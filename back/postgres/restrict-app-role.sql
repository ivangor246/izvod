\set ON_ERROR_STOP on

BEGIN;
SET LOCAL search_path = pg_catalog;

SELECT current_user AS app_role, current_database() AS app_db, rolsuper AS is_superuser,
       oid = 10 AS is_bootstrap_role
FROM pg_roles WHERE rolname = current_user \gset

\if :is_superuser
    \if :is_bootstrap_role
        SELECT CASE WHEN :'app_role' = 'izvod_local_admin' THEN 'izvod_bootstrap_admin'
                    ELSE 'izvod_local_admin' END AS admin_role,
               format('izvod_role_setup_%s', pg_backend_pid()) AS setup_role \gset
        SELECT rolpassword AS app_verifier FROM pg_authid WHERE rolname = current_user \gset

        -- PostgreSQL requires the bootstrap role to remain a superuser.
        CREATE ROLE :"setup_role" SUPERUSER NOLOGIN;
        SET LOCAL SESSION AUTHORIZATION :"setup_role";
        ALTER ROLE :"app_role" RENAME TO :"admin_role";
        ALTER ROLE :"admin_role" PASSWORD NULL;
        CREATE ROLE :"app_role" LOGIN PASSWORD :'app_verifier';
        ALTER DATABASE :"app_db" OWNER TO :"app_role";

        SELECT format('ALTER SCHEMA izvod OWNER TO %I', :'app_role')
        WHERE to_regnamespace('izvod') IS NOT NULL \gexec
        SELECT format('ALTER TABLE %I.%I OWNER TO %I', schemaname, tablename, :'app_role')
        FROM pg_tables
        WHERE tableowner = :'admin_role'
          AND (schemaname = 'izvod'
               OR (schemaname = 'public' AND tablename IN ('_sqlx_migrations', '_izvod_migrations'))) \gexec

        RESET SESSION AUTHORIZATION;
        DROP ROLE :"setup_role";
    \else
        DO $$ BEGIN RAISE EXCEPTION 'Expected the original Izvod bootstrap role'; END $$;
    \endif
\endif

COMMIT;
