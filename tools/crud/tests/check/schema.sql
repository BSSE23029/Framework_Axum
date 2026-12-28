create table categories (
    id bigint generated always as identity primary key,
    tenant_id bigint not null references tenants,
    name text not null,
    active boolean not null default true
);
create table orders (
    id bigint generated always as identity primary key,
    tenant_id bigint not null references tenants,
    name text not null,
    note text,
    category_id bigint references categories,
    owner_id bigint references users,
    due_on date
);
create table order_lines (
    id bigint generated always as identity primary key,
    tenant_id bigint not null references tenants,
    order_id bigint not null references orders,
    title text not null,
    qty integer not null check (qty > 0),
    price double precision
);
