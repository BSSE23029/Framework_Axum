select id, email, phone, full_name, language, active from users
where id = $1 and exists (select 1 from user_roles ur where ur.user_id = users.id and ur.tenant_id = $2)
