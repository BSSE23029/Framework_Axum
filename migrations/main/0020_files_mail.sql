create table attachments (
  id bigint generated always as identity primary key,
  tenant_id bigint not null references tenants,
  storage text not null default 'local' check (storage in ('local', 's3')),
  object_key text not null unique,
  file_name text not null,
  content_type text not null default 'application/octet-stream',
  size_bytes bigint,
  status text not null default 'pending' check (status in ('pending', 'uploaded', 'rejected')),
  created_at timestamptz not null default now(),
  uploaded_at timestamptz
);
create index attachments_tenant_idx on attachments (tenant_id, id);
insert into permissions (name, group_name) values ('files.write', 'files') on conflict do nothing;
insert into role_permissions (role_id, permission_id) select r.id, p.id from roles r, permissions p where r.name = 'admin' and p.name = 'files.write' on conflict do nothing;

insert into permissions (name) values ('email.send') on conflict do nothing;
insert into role_permissions select r.id, p.id from roles r, permissions p where r.name = 'admin' and p.name = 'email.send' on conflict do nothing;
