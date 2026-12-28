select coalesce(sum(delta), 0)::bigint as "balance!" from credit_ledger where tenant_id = $1 and user_id = $2
