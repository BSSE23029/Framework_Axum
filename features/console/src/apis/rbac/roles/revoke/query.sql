-- The platform role keeps its own right, or nobody could give it back.
delete from role_permissions
where role_id = $1 and permission_id = $2 and not exists (
    select 1 from roles r, permissions p
    where r.id = $1 and p.id = $2 and r.name = 'platform_admin' and p.name = 'platform.admin')
