export const hexVal = (c: number): number => {

  if (c >= 48 && c <= 57) {

    return c - 48

  }

  if (c >= 97 && c <= 102) {

    return c - 87

  }

  if (c >= 65 && c <= 70) {

    return c - 55

  }

  return 0

}
