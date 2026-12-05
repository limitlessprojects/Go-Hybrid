package sortedorder

import (
	"bufio"
	"encoding/binary"
	"fmt"
	"io"
	"math"
	"os"
)

var corpusMagic = [4]byte{'S', 'O', 'R', 'D'}

const corpusVersion = 1

func WriteCorpus(path string, order Order, runs [][]uint64) error {
	if err := validateOrder(order); err != nil {
		return err
	}
	if len(runs) > math.MaxUint32 {
		return fmt.Errorf("corpus has %d runs, exceeds uint32", len(runs))
	}
	for _, run := range runs {
		if len(run) > math.MaxUint16 {
			return fmt.Errorf("run length %d exceeds uint16", len(run))
		}
	}
	file, err := os.Create(path)
	if err != nil {
		return err
	}
	writer := bufio.NewWriter(file)
	header := make([]byte, 16)
	copy(header[:4], corpusMagic[:])
	header[4] = corpusVersion
	header[5] = byte(order)
	binary.LittleEndian.PutUint32(header[8:12], uint32(len(runs)))
	if _, err := writer.Write(header); err != nil {
		_ = file.Close()
		return err
	}
	for _, run := range runs {
		var length [2]byte
		binary.LittleEndian.PutUint16(length[:], uint16(len(run)))
		if _, err := writer.Write(length[:]); err != nil {
			_ = file.Close()
			return err
		}
		var word [8]byte
		for _, bits := range run {
			binary.LittleEndian.PutUint64(word[:], bits)
			if _, err := writer.Write(word[:]); err != nil {
				_ = file.Close()
				return err
			}
		}
	}
	if err := writer.Flush(); err != nil {
		_ = file.Close()
		return err
	}
	return file.Close()
}

func ReadCorpus(reader io.Reader) (Order, [][]uint64, error) {
	header := make([]byte, 16)
	if _, err := io.ReadFull(reader, header); err != nil {
		return 0, nil, err
	}
	if string(header[:4]) != string(corpusMagic[:]) || header[4] != corpusVersion || header[6] != 0 || header[7] != 0 || !allZero(header[12:16]) {
		return 0, nil, fmt.Errorf("invalid corpus header")
	}
	order := Order(header[5])
	if err := validateOrder(order); err != nil {
		return 0, nil, err
	}
	count := binary.LittleEndian.Uint32(header[8:12])
	if count > 1_000_000 {
		return 0, nil, fmt.Errorf("corpus count %d exceeds limit", count)
	}
	runs := make([][]uint64, 0, count)
	var length [2]byte
	var word [8]byte
	for range count {
		if _, err := io.ReadFull(reader, length[:]); err != nil {
			return 0, nil, err
		}
		n := int(binary.LittleEndian.Uint16(length[:]))
		if n > 1<<20 {
			return 0, nil, fmt.Errorf("run length %d exceeds limit", n)
		}
		run := make([]uint64, n)
		for i := range run {
			if _, err := io.ReadFull(reader, word[:]); err != nil {
				return 0, nil, err
			}
			run[i] = binary.LittleEndian.Uint64(word[:])
		}
		runs = append(runs, run)
	}
	trailing, err := io.Copy(io.Discard, reader)
	if err != nil {
		return 0, nil, err
	}
	if trailing != 0 {
		return 0, nil, fmt.Errorf("corpus has %d trailing bytes", trailing)
	}
	return order, runs, nil
}

func allZero(data []byte) bool {
	for _, b := range data {
		if b != 0 {
			return false
		}
	}
	return true
}
