-- Files linked to any record. `record_table` is a name the caller chooses, not checked against a table.
-- No cascade: a file that is still linked cannot be deleted.
create table record_attachments (
  id bigint generated always as identity primary key,
  tenant_id bigint not null references tenants,
  record_table text not null check (record_table ~ '^[a-z0-9_]{1,63}$'),
  record_id bigint not null,
  attachment_id bigint not null references attachments,
  created_by bigint,
  created_at timestamptz not null default now(),
  unique (tenant_id, record_table, record_id, attachment_id)
);
create index record_attachments_file_idx on record_attachments (attachment_id);
insert into permissions (name, group_name) values ('attachments.read', 'files'), ('attachments.write', 'files') on conflict (name) do nothing;
insert into role_permissions (role_id, permission_id)
select r.id, p.id from roles r, permissions p where r.name = 'admin' and p.name in ('attachments.read', 'attachments.write')
on conflict do nothing;
