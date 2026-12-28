select relname::text as "table_name!", n_live_tup::bigint as "row_estimate!" from pg_stat_user_tables order by relname
