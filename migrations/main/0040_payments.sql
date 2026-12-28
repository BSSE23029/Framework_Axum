-- Payments: plans, subscriptions, credits, invoices, payment methods (OTP) and gateway transactions.
-- Tenant-scoped tables carry tenant_id and no foreign keys to main-only tables, so the same file
-- can run in a per-database tenant. payment_refs and permissions live in main.

create table payment_refs (
    reference text primary key,
    tenant_id bigint not null references tenants,
    user_id bigint not null references users,
    gateway text not null,
    gateway_ref text,
    created_at timestamptz not null default now()
);
create index payment_refs_gateway_ref on payment_refs (gateway, gateway_ref);

create table payment_plans (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    name text not null,
    price_cents bigint not null check (price_cents >= 0),
    currency text not null check (char_length(currency) = 3),
    duration_days int not null check (duration_days > 0),
    credits bigint not null default 0 check (credits >= 0),
    grants text[] not null default '{}',
    apple_product_id text,
    active boolean not null default true,
    created_at timestamptz not null default now(),
    unique (tenant_id, apple_product_id)
);

create table subscriptions (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    plan_id bigint not null references payment_plans,
    status text not null check (status in ('active', 'cancelled', 'expired')),
    starts_at timestamptz not null default now(),
    expires_at timestamptz not null,
    auto_renew boolean not null default false,
    gateway text not null,
    gateway_subscription_id text,
    created_at timestamptz not null default now(),
    unique (tenant_id, gateway, gateway_subscription_id)
);
create index subscriptions_user on subscriptions (tenant_id, user_id);

create table transactions (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    plan_id bigint not null references payment_plans,
    subscription_id bigint references subscriptions,
    reference text not null unique,
    gateway text not null,
    gateway_ref text,
    amount_cents bigint not null check (amount_cents >= 0),
    currency text not null,
    status text not null check (status in ('pending', 'paid', 'failed')),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);

create table invoices (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    transaction_id bigint not null unique references transactions,
    number text not null unique,
    amount_cents bigint not null,
    currency text not null,
    issued_at timestamptz not null default now()
);
create index invoices_user on invoices (tenant_id, user_id);

create table credit_ledger (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    subscription_id bigint references subscriptions,
    delta bigint not null,
    reason text not null,
    created_at timestamptz not null default now()
);
create index credit_ledger_user on credit_ledger (tenant_id, user_id);

create table permission_grants (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    subscription_id bigint not null references subscriptions,
    permission text not null,
    expires_at timestamptz not null,
    unique (subscription_id, permission)
);
create index permission_grants_user on permission_grants (tenant_id, user_id, permission);

create table payment_methods (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    gateway text not null,
    label text not null check (char_length(label) between 1 and 100),
    verified boolean not null default false,
    is_default boolean not null default false,
    active boolean not null default true,
    created_at timestamptz not null default now()
);
create index payment_methods_user on payment_methods (tenant_id, user_id);

create table payment_method_otps (
    id bigint generated always as identity primary key,
    method_id bigint not null references payment_methods on delete cascade,
    code_hash text not null,
    expires_at timestamptz not null,
    attempts int not null default 0 check (attempts >= 0),
    used boolean not null default false,
    created_at timestamptz not null default now()
);

create table webhook_events (
    gateway text not null,
    event_id text not null,
    received_at timestamptz not null default now(),
    primary key (gateway, event_id)
);

insert into permissions (name, group_name) values
    ('payments.plans.read', 'payments'), ('payments.plans.write', 'payments'),
    ('payments.checkout', 'payments'), ('payments.subscriptions.read', 'payments'),
    ('payments.subscriptions.write', 'payments'), ('payments.credits.read', 'payments'),
    ('payments.credits.use', 'payments'), ('payments.invoices.read', 'payments'),
    ('payments.methods.read', 'payments'), ('payments.methods.write', 'payments')
on conflict (name) do nothing;

insert into role_permissions (role_id, permission_id)
select r.id, p.id from roles r join permissions p on p.group_name = 'payments'
where r.name = 'admin'
on conflict do nothing;
