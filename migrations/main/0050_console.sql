create table admin_audit (id bigint generated always as identity primary key, user_id bigint not null references users, tenant_id bigint not null references tenants, action text not null, target text not null default '', created_at timestamptz not null default now());
create index admin_audit_created_idx on admin_audit (created_at);
