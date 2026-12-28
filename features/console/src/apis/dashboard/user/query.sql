select u.id, u.email, u.active,
  (select coalesce(array_agg(r.name order by r.name), array[]::text[])
     from user_roles ur join roles r on r.id = ur.role_id
     where ur.user_id = u.id and ur.tenant_id = $2 and ur.active) as "roles!: Vec<String>",
  (select count(*) from user_activity a where a.user_id = u.id and a.tenant_id = $2 and a.created_at > now() - interval '24 hours') as "activity_24h!",
  (select count(*) from devices d where d.user_id = u.id) as "devices!"
from users u where u.id = $1
  and exists (select 1 from user_roles m where m.user_id = u.id and m.tenant_id = $2)
