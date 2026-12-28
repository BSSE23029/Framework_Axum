insert into credit_ledger (tenant_id, user_id, delta, reason)
select $1, $2, -$3::bigint, 'consume'
where (select coalesce(sum(delta), 0) from credit_ledger where tenant_id = $1 and user_id = $2) >= $3::bigint
