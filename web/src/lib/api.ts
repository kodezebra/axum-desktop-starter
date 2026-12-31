// Clinic REST client. Wire shapes mirror the Rust domain types
// (snake_case fields, UUIDs as strings, timestamps as RFC3339).
//
// Implementation is split by domain under ./api/; this module re-exports
// the whole public surface so existing `$lib/api` imports keep working.
export * from './api/auth';
export * from './api/patients';
export * from './api/queue';
export * from './api/clinical';
export * from './api/dashboard';
export * from './api/pharmacy';
export * from './api/billing';
export * from './api/lab';
export * from './api/staff';
export * from './api/operations';
export * from './api/format';
export * from './api/references';
