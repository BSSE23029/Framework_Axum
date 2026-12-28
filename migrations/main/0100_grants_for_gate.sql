-- Grants are read by the access gate in the main database; with a database per tenant the
-- subscription lives elsewhere, and subscription ids repeat across tenants.
alter table permission_grants
    drop constraint permission_grants_subscription_id_fkey,
    drop constraint permission_grants_subscription_id_permission_key,
    add constraint permission_grants_once unique (tenant_id, subscription_id, permission);
