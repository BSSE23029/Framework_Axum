-- Rights over the whole installation (database explorer, logs, global roles), apart from tenant admin.
insert into permissions (name, group_name) values ('platform.admin', 'platform') on conflict (name) do nothing;
insert into roles (name, seniority) values ('platform_admin', 0) on conflict (name) do nothing;
insert into role_permissions (role_id, permission_id)
select r.id, p.id from roles r, permissions p
where r.name = 'platform_admin' and p.name in ('platform.admin', 'admin')
on conflict do nothing;
