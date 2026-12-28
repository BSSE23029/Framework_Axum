-- Translated record values and enum labels. `key` is the record id, group name or enum label.
create table translations (
  tenant_id bigint not null references tenants,
  entity text not null,
  key text not null,
  field text not null default 'name',
  language text not null,
  body text not null,
  updated_at timestamptz not null default now(),
  primary key (tenant_id, entity, language, key, field)
);
insert into permissions (name, group_name) values ('translations.write', 'translations') on conflict do nothing;
insert into role_permissions select r.id, p.id from roles r, permissions p where r.name = 'admin' and p.name = 'translations.write' on conflict do nothing;
insert into messages (code, body) values ('item.created', 'Item created.'), ('item.updated', 'Item updated.'), ('item.deleted', 'Item deleted.') on conflict do nothing;
