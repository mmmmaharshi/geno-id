; GenoID-PIC profile for PIC10F200.
; Valid RFC 9562 v8 layout (layout.json):
;   counter 16 monotonic, random 32, shard allowed 1..5 (4 bits),
;   random 8, random 6, random 56.
; One exact bitstream per identifier:
;   102 filler bits + exact Fast Dice Roller draw for the 5-value shard.
; Expected random bits = 102 + E(5) = 105.6, with H = 102 + log2(5) = 104.32.
; Output: 16 bytes MSB-first, GP0 data, GP1 clock (idle low).

    PROCESSOR 10F200
    #include <p10f200.inc>

VA      EQU 0x10
VB      EQU 0x11
VC      EQU 0x12
VD      EQU 0x13
VE      EQU 0x14
VTMP    EQU 0x15
VCNTH   EQU 0x16
VCNTL   EQU 0x17
VOUT    EQU 0x18
VIDX    EQU 0x19
VBIT    EQU 0x1A
RBUF    EQU 0x1C
RCNT    EQU 0x1D
FV      EQU 0x1E
FC      EQU 0x1F

    ORG 0x000
RESET:
    movlw 0x00
    tris GPIO
    bcf GPIO,0
    bcf GPIO,1
    movlw 0xF1
    movwf VA
    movlw 0xEE
    movwf VB
    movwf VC
    movwf VD
    clrf VCNTH
    clrf VCNTL
    clrf RBUF
    clrf RCNT
    goto MAIN

; JSF8 PRNG: state VA..VD, returns one byte in W.
PRNG:
    bcf STATUS,C
    rlf VB,w
    btfss STATUS,C
    goto PRNG_R1
    iorlw 0x01
PRNG_R1:
    subwf VA,w
    movwf VE
    swapf VC,w
    xorwf VB,w
    movwf VTMP
    movf VC,w
    addwf VD,w
    movwf VB
    movf VD,w
    addwf VE,w
    movwf VC
    movf VE,w
    addwf VTMP,w
    movwf VD
    movf VTMP,w
    movwf VA
    return

; Exact Fast Dice Roller for n = 5 from the shared bit reservoir.
; Returns shard index 0..4 in W. Expected bits E(5) = 3.6.
FDR5:
    movlw 1
    movwf FV
    clrf FC
FDR_LOOP:
    bcf STATUS,C
    rlf FV,f
    bcf STATUS,C
    rlf FC,f
    movf RCNT,w
    btfss STATUS,Z
    goto FDR_BIT
    call PRNG
    movf VD,w
    movwf RBUF
    movlw 8
    movwf RCNT
FDR_BIT:
    bcf STATUS,C
    rrf RBUF,f
    decf RCNT,f
    btfsc STATUS,C
    incf FC,f
    movlw 5
    subwf FV,w
    btfss STATUS,C
    goto FDR_LOOP
    movlw 5
    subwf FC,w
    btfss STATUS,C
    goto FDR_DONE
    movlw 5
    subwf FV,f
    movlw 5
    subwf FC,f
    goto FDR_LOOP
FDR_DONE:
    return

; Read VBIT bits from the shared bit reservoir, MSB-first into VOUT.
NEXT_BITS:
    clrf VOUT
NB_LOOP:
    movf RCNT,w
    btfss STATUS,Z
    goto NB_BIT
    call PRNG
    movf VD,w
    movwf RBUF
    movlw 8
    movwf RCNT
NB_BIT:
    bcf STATUS,C
    rrf RBUF,f
    decf RCNT,f
    rlf VOUT,f
    decfsz VBIT,f
    goto NB_LOOP
    movf VOUT,w
    return

; Shift OUTB (in W) MSB-first on GP0, one clock pulse on GP1 per bit.
OUTPUT:
    movwf VOUT
    movlw 8
    movwf VBIT
OUTBIT:
    bcf STATUS,C
    rlf VOUT,f
    btfss STATUS,C
    goto OUTZERO
    bsf GPIO,0
    goto OUTCLK
OUTZERO:
    bcf GPIO,0
OUTCLK:
    bsf GPIO,1
    nop
    bcf GPIO,1
    decfsz VBIT,f
    goto OUTBIT
    return

MAIN:
    incf VCNTL,f
    btfsc STATUS,Z
    incf VCNTH,f
    clrf VIDX
BYTELOOP:
    movf VIDX,w
    xorlw 0
    btfsc STATUS,Z
    goto EMIT_HI
    movf VIDX,w
    xorlw 1
    btfsc STATUS,Z
    goto EMIT_LO
    movf VIDX,w
    xorlw 6
    btfsc STATUS,Z
    goto EMIT_SHARD
    movf VIDX,w
    xorlw 8
    btfsc STATUS,Z
    goto EMIT_VARIANT
    movlw 8
    movwf VBIT
    call NEXT_BITS
    movf VOUT,w
    call OUTPUT
    goto NEXTBYTE
EMIT_HI:
    movf VCNTH,w
    call OUTPUT
    goto NEXTBYTE
EMIT_LO:
    movf VCNTL,w
    call OUTPUT
    goto NEXTBYTE
EMIT_SHARD:
    call FDR5
    movf FC,w
    movwf VTMP
    incf VTMP,w
    iorlw 0x80
    call OUTPUT
    goto NEXTBYTE
EMIT_VARIANT:
    movlw 6
    movwf VBIT
    call NEXT_BITS
    movf VOUT,w
    iorlw 0x80
    call OUTPUT
NEXTBYTE:
    incf VIDX,f
    movf VIDX,w
    xorlw 0x10
    btfss STATUS,Z
    goto BYTELOOP
    goto MAIN

    __CONFIG _WDTE_OFF & _CP_OFF & _MCLRE_OFF

    END
