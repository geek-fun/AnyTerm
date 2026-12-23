import {
  changeFields,
  credential,
  linked,
  usableMethods,
  type Profile,
} from '../src/mobile/accountSecurity';

jest.mock('../src/mobile/account', () => ({ accountRequest: jest.fn() }));
const profile: Profile = {
  accountId: 'user',
  email: 'user@example.test',
  verified: true,
  relayDisabled: false,
  appleRevoked: true,
  methods: ['apple', 'google', 'password'],
  access: { mobile: { phone: null, tablet: null }, deviceLimit: 3, deviceUsed: 0 },
};
const owner = { ...credential('apple'), password: 'stale', email: 'stale@example.test' };
const other = { ...credential(), email: '  other@example.test ', password: 'current' };

test('account verification excludes revoked and unavailable providers', () => {
  expect(linked(profile, 'apple')).toBe(false);
  expect(usableMethods({ apple: true, google: false }, profile)).toEqual(['password']);
  expect(
    usableMethods({ apple: true, google: true }, { ...profile, methods: ['apple', 'google'] }),
  ).toEqual(['google']);
  expect(
    usableMethods({ apple: false, google: false }, { ...profile, methods: ['google'] }),
  ).toEqual([]);
});
test('merge isolates verification from stale form values and trims the second identity', () => {
  expect(changeFields({ kind: 'merge' }, owner, other, 'unused', 'unused', false)).toEqual({
    kind: 'merge',
    proof: { method: 'apple' },
    other: { method: 'password', email: 'other@example.test', password: 'current' },
  });
});
test('device revocation identifies mobile activation and desktop revision independently', () => {
  const phone = {
    activationId: 'a1',
    id: 'phone',
    model: 'test',
    platform: 'android',
    lastSeenAt: null,
  };
  const desktop = {
    id: 'machine',
    name: 'test',
    platform: 'macos',
    modified: 'rev1',
    lastSeenAt: null,
  };
  expect(
    changeFields({ kind: 'revoke-mobile', device: phone }, owner, other, '', '', false),
  ).toEqual({ kind: 'revoke-mobile', proof: { method: 'apple' }, activationId: 'a1' });
  expect(
    changeFields({ kind: 'revoke-desktop', device: desktop }, owner, other, '', '', false),
  ).toEqual({
    kind: 'revoke-desktop',
    proof: { method: 'apple' },
    deviceId: 'machine',
    revision: 'rev1',
  });
});
test('logout and deletion do not include unrelated identity or credential edits', () => {
  expect(changeFields({ kind: 'logout-others' }, other, owner, 'unused', 'unused', true)).toEqual({
    kind: 'logout-others',
    proof: { method: 'password', password: 'current' },
  });
  expect(changeFields({ kind: 'delete' }, owner, other, 'unused', 'unused', false)).toEqual({
    kind: 'delete',
    proof: { method: 'apple' },
    confirm: false,
  });
});
