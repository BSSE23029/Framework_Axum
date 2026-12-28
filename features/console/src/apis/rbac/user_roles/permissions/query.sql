insert into user_role_permissions (user_role_id, permission_id, allowed)
select $1, id, $3 from permissions where id = any($2)
on conflict (user_role_id, permission_id) do update set allowed = excluded.allowed
