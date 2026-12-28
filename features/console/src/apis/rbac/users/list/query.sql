select id, email, phone, full_name, language, active, created_at from users
where exists (select 1 from user_roles ur where ur.user_id = users.id and ur.tenant_id = $1)
