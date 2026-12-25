import {
  siAlmalinux,
  siAlpinelinux,
  siAndroid,
  siApple,
  siArchlinux,
  siCentos,
  siDebian,
  siFedora,
  siFreebsd,
  siKalilinux,
  siLinux,
  siLinuxmint,
  siNixos,
  siOpensuse,
  siRaspberrypi,
  siRedhat,
  siRockylinux,
  siUbuntu,
} from 'simple-icons';

const windows = {
  slug: 'windows',
  path: 'M1 1h10.25v10.25H1zM12.75 1H23v10.25H12.75zM1 12.75h10.25V23H1zM12.75 12.75H23V23H12.75z',
};
const logos = [
  ['windows', windows],
  ['macos', siApple],
  ['ios', siApple],
  ['linux mint', siLinuxmint],
  ['linux', siLinux],
  ['ubuntu', siUbuntu],
  ['debian', siDebian],
  ['fedora', siFedora],
  ['red hat', siRedhat],
  ['centos', siCentos],
  ['rocky linux', siRockylinux],
  ['almalinux', siAlmalinux],
  ['alpine linux', siAlpinelinux],
  ['arch linux', siArchlinux],
  ['raspberry pi os', siRaspberrypi],
  ['kali linux', siKalilinux],
  ['opensuse', siOpensuse],
  ['suse', siOpensuse],
  ['nixos', siNixos],
  ['freebsd', siFreebsd],
  ['android', siAndroid],
  ['amazon linux', siLinux],
  ['oracle linux', siLinux],
] as const;

export const systemLogo = (name?: string | null) => {
  const normalized = name?.trim().toLowerCase() ?? '';
  return logos.find(
    ([prefix]) => normalized === prefix || normalized.startsWith(prefix + ' '),
  )?.[1];
};
