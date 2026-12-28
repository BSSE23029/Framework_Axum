select id as "value!", coalesce(nullif(full_name, ''), email) as "label!" from users
where active and exists (select 1 from user_roles ur where ur.user_id = users.id and ur.tenant_id = $1)
order by 2
