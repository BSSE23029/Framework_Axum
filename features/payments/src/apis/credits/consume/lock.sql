select pg_advisory_xact_lock(hashtextextended('credits:' || $1::bigint || ':' || $2::bigint, 0))::text
