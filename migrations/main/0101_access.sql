-- Departments and designations for row scoping; activity is per tenant.
create table departments (
    id bigint generated always as identity primary key,
    tenant_id bigint not null references tenants,
    name text not null,
    unique (tenant_id, name)
);
create table designations (
    id bigint generated always as identity primary key,
    tenant_id bigint not null references tenants,
    name text not null,
    senior_id bigint references designations,
    unique (tenant_id, name)
);
alter table user_roles
    add column department_id bigint references departments,
    add column designation_id bigint references designations;
create index permission_grants_live on permission_grants (user_id, tenant_id, expires_at);
alter table user_activity add column tenant_id bigint;
