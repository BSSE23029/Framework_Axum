update payment_methods m
set verified = true,
    is_default = m.is_default or not exists (
        select 1 from payment_methods d
        where d.tenant_id = m.tenant_id and d.user_id = m.user_id and d.id <> m.id and d.is_default and d.active)
where m.tenant_id = $1 and m.user_id = $2 and m.id = $3
