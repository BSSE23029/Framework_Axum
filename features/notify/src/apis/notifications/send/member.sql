select exists (select 1 from user_roles where user_id = $1 and tenant_id = $2) as "member!"
