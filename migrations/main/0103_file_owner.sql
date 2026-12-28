-- No foreign key: with a database per tenant the user lives elsewhere. Rows from before have no owner
-- and stay reachable only with files.any.
alter table attachments add column owner_id bigint;
insert into permissions (name, group_name) values ('files.any', 'files') on conflict (name) do nothing;
insert into role_permissions (role_id, permission_id)
select r.id, p.id from roles r, permissions p where r.name = 'admin' and p.name = 'files.any'
on conflict do nothing;
