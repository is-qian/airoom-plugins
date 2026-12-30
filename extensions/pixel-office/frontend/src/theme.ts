const key = 'airoom.pixel-office.theme';

export type Theme = 'dark' | 'light';

export function readTheme(): Theme {
  try {
    return localStorage.getItem(key) === 'light' ? 'light' : 'dark';
  } catch {
    return 'dark';
  }
}

export function saveTheme(theme: Theme) {
  try {
    localStorage.setItem(key, theme);
  } catch {
    // Keep the in-memory choice when the webview blocks storage.
  }
}

const light = {
  accents: ['#ffca85', '#8ad6ff', '#c8afff', '#ff9ba6', '#a3df92'],
  floor: {
    gap: '#944650', plank: '#c57056', alternate: '#d3805d', bevel: '#e79865', seam: '#a65854',
    knot: '#b26251', grain: '#de895d', border: '#64344a', edge: '#ad6054',
  },
  window: {
    shelf: '#60394a', recess: '#382744', ledge: '#dd8961', frame: '#9b5b5c', sill: '#6c374a',
    tint: 'transparent',
  },
  partition: {
    base: '#426077', glass: '#73b5c0', sheen: '#a2dcd6', glint: '#ccf6e8', rail: '#b16351',
    rim: '#ffd18f', post: '#904957', edge: '#ef9561', threshold: '#713c46',
  },
  desk: {
    top: '#ffa971', rim: '#ffda8d', front: '#b55942', mat: '#a5484c', shadow: '#62324b77',
  },
  meeting: {
    rail: '#67394a', rim: '#ee9b63', wallLight: '#ffb46733', frame: '#ab5a43', chalkTray: '#ffbf79',
    divider: '#874650', shadow: '#6e3749', tableSide: '#985048', grain: '#ffbf8680',
    paper: '#fff0c4', cup: '#ffefc6', objectShadow: '#ac5c48', cupShadow: '#be6649',
  },
  rooms: [
    { wall: '#a66251', rug: '#336464', edge: '#79b8a0', seat: '#538780', trim: '#ffce81', board: '#204845',
      table: '#ef995f', rim: '#ffcf86', seam: '#d67c50' },
    { wall: '#875465', rug: '#48436d', edge: '#9686c0', seat: '#756699', trim: '#ffad92', board: '#283e57',
      table: '#e68b70', rim: '#ffcca2', seam: '#d37965' },
  ],
};

export type Palette = typeof light;

const dark: Palette = {
  accents: ['#e6b476', '#7cbce5', '#b69de0', '#e68b9c', '#91cb93'],
  floor: {
    gap: '#17192b', plank: '#2b2f44', alternate: '#30354a', bevel: '#3b4057', seam: '#202439',
    knot: '#25293b', grain: '#383d53', border: '#14172a', edge: '#46506a',
  },
  window: {
    shelf: '#37314a', recess: '#17192c', ledge: '#946154', frame: '#585572', sill: '#221f33',
    tint: '#0a153e59',
  },
  partition: {
    base: '#20344b', glass: '#2b5066', sheen: '#366079', glint: '#528fa2', rail: '#524354',
    rim: '#ac7b60', post: '#42394d', edge: '#986953', threshold: '#141727',
  },
  desk: {
    top: '#896050', rim: '#cd9366', front: '#553644', mat: '#181b2a', shadow: '#090d2099',
  },
  meeting: {
    rail: '#312739', rim: '#906653', wallLight: '#96c4ff14', frame: '#583c42', chalkTray: '#b4825c',
    divider: '#4e3b47', shadow: '#14172c', tableSide: '#4e343b', grain: '#dfa07645',
    paper: '#b7b7bf', cup: '#dbc3a2', objectShadow: '#48313a', cupShadow: '#52313d',
  },
  rooms: [
    { wall: '#263548', rug: '#16343d', edge: '#417773', seat: '#35605f', trim: '#d8a362', board: '#163535',
      table: '#755044', rim: '#c78b5b', seam: '#5e413d' },
    { wall: '#373048', rug: '#282742', edge: '#635a89', seat: '#504973', trim: '#c79082', board: '#252b49',
      table: '#714753', rim: '#c6897e', seam: '#5b3946' },
  ],
};

export const palettes = { dark, light };
