/** @type {import('jest').Config} */
export default {
  testEnvironment: 'node',
  extensionsToTreatAsEsm: ['.ts'],
  moduleNameMapper: {
    '^(\\.{1,2}/.*)\\.js$': '$1',
  },
  transform: {
    '^.+\\.ts$': [
      'babel-jest',
      {
        presets: [['@babel/preset-typescript']],
        babelrc: false,
        configFile: false,
      },
    ],
  },
  testMatch: ['**/tests/**/*.test.ts'],
};
