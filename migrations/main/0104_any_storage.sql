-- Backends are code now (fw_core::storage::Storage), so the table does not list them.
alter table attachments drop constraint attachments_storage_check;
